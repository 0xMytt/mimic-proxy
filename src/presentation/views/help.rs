//! 帮助视图
//!
//! 显示应用的帮助信息和快捷键说明

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};
use crossterm::event::KeyEvent;
use anyhow::Result as AnyhowResult;

use crate::shared::infrastructure::theme::THEME;
use crate::shared::infrastructure::view::View;

/// 帮助条目
struct HelpEntry {
    /// 分类标题
    category: &'static str,
    /// 快捷键
    shortcut: &'static str,
    /// 描述
    description: &'static str,
}

/// 帮助视图
pub struct HelpView;

impl HelpView {
    /// 创建新的帮助视图
    pub fn new() -> Self {
        Self
    }

    /// 获取所有帮助条目
    fn get_entries() -> Vec<HelpEntry> {
        vec![
            // Global Shortcuts
            HelpEntry { category: "Global", shortcut: "^Q", description: "Quit" },
            HelpEntry { category: "Global", shortcut: "Space 1-7", description: "Switch View" },
            HelpEntry { category: "Global", shortcut: "^Tab", description: "Next View" },

            // History View
            HelpEntry { category: "History", shortcut: "↑/k", description: "Navigate Up" },
            HelpEntry { category: "History", shortcut: "↓/j", description: "Navigate Down" },
            HelpEntry { category: "History", shortcut: "Enter", description: "View Details" },
            HelpEntry { category: "History", shortcut: "r", description: "Send to Replay" },
            HelpEntry { category: "History", shortcut: "i", description: "Toggle Intercept" },
            HelpEntry { category: "History", shortcut: "/f", description: "Open Filter" },
            HelpEntry { category: "History", shortcut: "Esc", description: "Close Filter" },

            // Details View
            HelpEntry { category: "Details", shortcut: "↑/k", description: "Scroll Up" },
            HelpEntry { category: "Details", shortcut: "↓/j", description: "Scroll Down" },
            HelpEntry { category: "Details", shortcut: "s", description: "Toggle HTTP/Hex" },
            HelpEntry { category: "Details", shortcut: "r", description: "Send to Replay" },

            // Intercept View
            HelpEntry { category: "Intercept", shortcut: "Space 1-7", description: "Switch View" },
            HelpEntry { category: "Intercept", shortcut: "^F", description: "Forward" },
            HelpEntry { category: "Intercept", shortcut: "^D", description: "Drop" },
            HelpEntry { category: "Intercept", shortcut: "?", description: "Toggle Help" },
            HelpEntry { category: "Intercept", shortcut: "Esc", description: "Normal Mode" },

            // Replay View
            HelpEntry { category: "Replay", shortcut: "Space 1-7", description: "Switch View" },
            HelpEntry { category: "Replay", shortcut: "↑/k", description: "Select Up" },
            HelpEntry { category: "Replay", shortcut: "↓/j", description: "Select Down" },
            HelpEntry { category: "Replay", shortcut: "Enter", description: "Edit/Send" },
            HelpEntry { category: "Replay", shortcut: "^L", description: "Load History" },
            HelpEntry { category: "Replay", shortcut: "Esc", description: "Return" },

            // Terminal View
            HelpEntry { category: "Terminal", shortcut: "Enter", description: "Input Mode" },
            HelpEntry { category: "Terminal", shortcut: "Esc", description: "Display Mode" },
            HelpEntry { category: "Terminal", shortcut: "^6", description: "Start/Stop" },
            HelpEntry { category: "Terminal", shortcut: "?", description: "Toggle Help" },

            // Logs View
            HelpEntry { category: "Logs", shortcut: "↑/k", description: "Scroll Up" },
            HelpEntry { category: "Logs", shortcut: "↓/j", description: "Scroll Down" },
            HelpEntry { category: "Logs", shortcut: "g", description: "Top" },
            HelpEntry { category: "Logs", shortcut: "G", description: "Bottom" },
        ]
    }
}

impl View for HelpView {
    fn render(&self, f: &mut Frame, area: Rect) {
        let entries = Self::get_entries();

        // 按 category 分组
        let mut current_category = "";
        let mut column_data: Vec<Vec<Line>> = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let mut current_col = 0;
        let mut lines_in_col = 0;
        let max_lines_per_col = (area.height - 2) as usize / 2; // 减去边框，每个条目占2行

        for entry in &entries {
            // 如果切换了分类，添加标题
            if entry.category != current_category {
                current_category = entry.category;

                // 检查是否需要切换列
                if lines_in_col + 2 > max_lines_per_col && current_col < 3 {
                    current_col += 1;
                    lines_in_col = 0;
                }

                if lines_in_col > 0 && current_col < 4 {
                    column_data[current_col].push(Line::from(""));
                    lines_in_col += 1;
                }

                if current_col < 4 {
                    column_data[current_col].push(Line::from(vec![
                        Span::styled(
                            format!("{}:", entry.category),
                            THEME.title,
                        ),
                    ]));
                    lines_in_col += 1;
                }
            }

            // 检查是否需要切换列
            if lines_in_col >= max_lines_per_col && current_col < 3 {
                current_col += 1;
                lines_in_col = 0;

                if current_col < 4 {
                    // 添加分类标题到新列
                    column_data[current_col].push(Line::from(vec![
                        Span::styled(
                            format!("{}:", entry.category),
                            THEME.title,
                        ),
                    ]));
                    lines_in_col += 1;
                }
            }

            // 添加快捷键条目
            if current_col < 4 {
                column_data[current_col].push(Line::from(vec![
                    Span::styled(
                        entry.shortcut,
                        THEME.help_keycap,
                    ),
                    Span::raw(" "),
                    Span::styled(entry.description, THEME.value),
                ]));
                lines_in_col += 1;
            }
        }

        // 创建4列布局（内部布局，不带边框）
        let inner_area = Block::default()
            .title(" Help ")
            .title_style(THEME.title)
            .borders(Borders::ALL)
            .border_style(THEME.border)
            .inner(area);

        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(25),
                Constraint::Percentage(25),
                Constraint::Percentage(25),
                Constraint::Percentage(25),
            ].as_ref())
            .split(inner_area);

        // 渲染每一列
        for (i, col_data) in column_data.iter().enumerate() {
            if i < 4 && !col_data.is_empty() {
                let paragraph = Paragraph::new(col_data.clone())
                    .wrap(Wrap { trim: true });

                f.render_widget(paragraph, chunks[i]);
            }
        }
    }

    fn handle_input(&mut self, _event: KeyEvent) -> AnyhowResult<()> {
        // 帮助视图不需要特殊输入处理
        Ok(())
    }

    fn name(&self) -> &str {
        "Help"
    }
}
