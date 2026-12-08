use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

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

    pub(super) fn label(self) -> &'static str {
        if self == Self::Waiting {
            "Waiting for compute allocation"
        } else {
            ""
        }
    }
}

#[derive(Default)]
pub(super) struct ComputeProviderStartupView {
    terminal: Option<ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>>,
}

impl ComputeProviderStartupView {
    pub(super) fn draw(&mut self, wait: StartupWait) -> Result<(), super::err::TuiError> {
        let label = wait.label();
        if label.is_empty() {
            return self.clear();
        }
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
                    frame.render_widget(ratatui::widgets::Paragraph::new(label), frame.area());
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
    use super::{ComputeProviderPhase, ComputeProviderStatus, StartupWait};

    #[test]
    fn startup_wait_clears_and_cannot_reopen_after_startup() {
        let mut wait = StartupWait::default();
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Waiting,
        });
        assert_eq!(wait.label(), "Waiting for compute allocation");
        wait.finish();
        wait.update(ComputeProviderStatus {
            phase: ComputeProviderPhase::Waiting,
        });
        assert_eq!(wait.label(), "");
    }
}
