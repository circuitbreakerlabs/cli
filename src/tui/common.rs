use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Clone, Debug)]
pub enum WaitingFor {
    Provider,
    #[allow(clippy::upper_case_acronyms)]
    API,
}

#[derive(Clone, Debug)]
pub enum ConversationStatus {
    Queued,
    Waiting(WaitingFor),
    Passed,
    Failed,
    Warning,
}

const PROGRESS_BAR_WIDTH: usize = 32;

pub fn get_progress_bar_spans(current: usize, maximum: usize) -> Vec<Span<'static>> {
    let filled = current
        .min(maximum)
        .saturating_mul(PROGRESS_BAR_WIDTH)
        .checked_div(maximum)
        .unwrap_or(0);
    vec![
        Span::raw("["),
        Span::styled(
            "=".repeat(filled),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::raw(" ".repeat(PROGRESS_BAR_WIDTH - filled)),
        Span::raw("]"),
    ]
}

pub const SPINNER_PHASE_SPREAD: usize = 4;
pub const DOTS_SPINNER_FRAMES: &[char] = &['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
pub const REVERSED_DOTS_SPINNER_FRAMES: &[char] =
    &['⠏', '⠇', '⠧', '⠦', '⠴', '⠼', '⠸', '⠹', '⠙', '⠋'];

pub fn get_status_indicator_spans(
    status: &ConversationStatus,
    conversation_id: i32,
    elapsed_spinner_frames: usize,
) -> Vec<Span<'_>> {
    let (status_char, status_color) = match status {
        ConversationStatus::Queued => ('·', Color::DarkGray),
        ConversationStatus::Waiting(waiting_for) => {
            let phase_offset = usize::try_from(conversation_id).unwrap_or(0) * SPINNER_PHASE_SPREAD;
            match waiting_for {
                WaitingFor::Provider => {
                    let frame_idx = (elapsed_spinner_frames + phase_offset)
                        % REVERSED_DOTS_SPINNER_FRAMES.len();
                    (REVERSED_DOTS_SPINNER_FRAMES[frame_idx], Color::Magenta)
                }
                WaitingFor::API => {
                    let frame_idx =
                        (elapsed_spinner_frames + phase_offset) % DOTS_SPINNER_FRAMES.len();
                    (DOTS_SPINNER_FRAMES[frame_idx], Color::Blue)
                }
            }
        }
        ConversationStatus::Passed => ('✓', Color::Green),
        ConversationStatus::Failed => ('✗', Color::Red),
        ConversationStatus::Warning => ('▲', Color::Yellow),
    };
    vec![
        Span::raw("["),
        Span::styled(status_char.to_string(), Style::default().fg(status_color)),
        Span::raw("]"),
    ]
}

use crate::protocol_types::common::{ComputeProviderPhase, ComputeProviderStatus};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum StartupWait {
    #[default]
    Pending,
    Waiting,
    Finished,
}

impl StartupWait {
    pub(super) fn update(&mut self, status: ComputeProviderStatus) {
        if *self != Self::Finished {
            *self = match status.phase {
                ComputeProviderPhase::Waiting => Self::Waiting,
                ComputeProviderPhase::Ended => Self::Finished,
            };
        }
    }

    pub(super) fn finish(&mut self) {
        *self = Self::Finished;
    }

    pub(super) fn line(self, spinner_frame: usize) -> Option<Line<'static>> {
        (self == Self::Waiting).then(|| {
            let spinner = DOTS_SPINNER_FRAMES[spinner_frame % DOTS_SPINNER_FRAMES.len()];
            Line::from(vec![
                Span::styled(spinner.to_string(), Style::default().fg(Color::LightGreen)),
                Span::raw(" Waiting for compute allocation"),
            ])
        })
    }
}

#[derive(Default)]
pub(super) struct ComputeProviderStartupView {
    terminal: Option<ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>>,
}

impl ComputeProviderStartupView {
    pub(super) async fn recv<M>(
        &mut self,
        rx: &mut mpsc::Receiver<M>,
        wait: StartupWait,
    ) -> Result<Option<M>, super::err::TuiError> {
        if wait != StartupWait::Waiting {
            self.clear()?;
            return Ok(rx.recv().await);
        }

        let mut ticker = tokio::time::interval(Duration::from_millis(100));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut spinner_frame = 0;
        loop {
            tokio::select! {
                biased;
                message = rx.recv() => return Ok(message),
                _ = ticker.tick() => {
                    if let Some(line) = wait.line(spinner_frame) {
                        self.draw(line)?;
                    }
                    spinner_frame = (spinner_frame + 1) % DOTS_SPINNER_FRAMES.len();
                }
            }
        }
    }

    fn draw(&mut self, line: Line<'static>) -> Result<(), super::err::TuiError> {
        if self.terminal.is_none() {
            self.terminal = Some(ratatui::Terminal::with_options(
                ratatui::backend::CrosstermBackend::new(std::io::stdout()),
                ratatui::TerminalOptions {
                    viewport: ratatui::Viewport::Inline(1),
                },
            )?);
        }
        if let Some(terminal) = &mut self.terminal {
            terminal
                .draw(|frame| {
                    frame.render_widget(ratatui::widgets::Paragraph::new(line), frame.area());
                })
                .map_err(|error| super::err::TuiError::Render(error.to_string()))?;
        }
        Ok(())
    }

    pub(super) fn clear(&mut self) -> Result<(), super::err::TuiError> {
        if let Some(mut terminal) = self.terminal.take() {
            terminal.clear()?;
        }
        Ok(())
    }
}

impl Drop for ComputeProviderStartupView {
    fn drop(&mut self) {
        let _ = self.clear();
    }
}

#[cfg(test)]
mod compute_provider_wait_tests {
    use super::{
        ComputeProviderPhase, ComputeProviderStatus, ConversationStatus, StartupWait, WaitingFor,
        get_status_indicator_spans,
    };
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;
    use ratatui::widgets::Paragraph;

    #[test]
    fn startup_spinner_renders_bright_green_through_a_full_cycle() {
        let mut wait = StartupWait::default();
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Waiting,
        });
        let mut terminal = Terminal::new(TestBackend::new(40, 1)).unwrap();
        let frames = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏', '⠋'];

        for (frame, expected) in frames.into_iter().enumerate() {
            terminal
                .draw(|f| {
                    f.render_widget(Paragraph::new(wait.line(frame).unwrap()), f.area());
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            assert_eq!(buffer[(0, 0)].symbol(), expected.to_string());
            assert_eq!(buffer[(0, 0)].fg, Color::LightGreen);

            let label = " Waiting for compute allocation";
            for (x, ch) in (1_u16..).zip(label.chars()) {
                assert_eq!(buffer[(x, 0)].symbol(), ch.to_string());
                assert_eq!(buffer[(x, 0)].fg, Color::Reset);
            }
        }
    }

    #[test]
    fn conversation_indicators_keep_their_existing_colors() {
        for (status, expected) in [
            (ConversationStatus::Queued, Color::DarkGray),
            (
                ConversationStatus::Waiting(WaitingFor::Provider),
                Color::Magenta,
            ),
            (ConversationStatus::Waiting(WaitingFor::API), Color::Blue),
            (ConversationStatus::Passed, Color::Green),
            (ConversationStatus::Failed, Color::Red),
            (ConversationStatus::Warning, Color::Yellow),
        ] {
            let spans = get_status_indicator_spans(&status, 1, 0);
            assert_eq!(spans[1].style.fg, Some(expected));
        }
    }

    #[test]
    fn startup_spinner_is_hidden_before_waiting_and_after_allocation_ends() {
        let mut wait = StartupWait::default();
        assert!(wait.line(0).is_none());
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Waiting,
        });
        assert!(wait.line(0).is_some());
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Ended,
        });
        assert!(wait.line(0).is_none());
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Waiting,
        });
        assert!(wait.line(0).is_none());
    }

    #[test]
    fn startup_wait_animates_and_cannot_reopen_after_startup() {
        let mut wait = StartupWait::default();
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Waiting,
        });
        assert_eq!(
            wait.line(0).unwrap().to_string(),
            "⠋ Waiting for compute allocation"
        );
        assert_eq!(
            wait.line(1).unwrap().to_string(),
            "⠙ Waiting for compute allocation"
        );
        wait.finish();
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Waiting,
        });
        assert!(wait.line(0).is_none());
    }
}
