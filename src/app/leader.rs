use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

use crate::app::app::ViewType;

/// 已定义的 Leader 组合
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaderCombo {
    SwitchView(ViewType),
    ToggleHelp,
    ToggleFullscreen,
    ToggleIntercept,
    Replay,
    Filter,
    ToggleDisplayMode,
    Bypass,
}

/// Leader 处理结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaderResult {
    Combo(LeaderCombo),
    Discarded,
    Waiting,
    NotActive,
}

enum State {
    Inactive,
    Pending { timestamp: Instant },
}

pub struct LeaderEngine {
    state: State,
    timeout: Duration,
}

impl LeaderEngine {
    const TIMEOUT: Duration = Duration::from_millis(500);

    pub fn new() -> Self {
        Self {
            state: State::Inactive,
            timeout: Self::TIMEOUT,
        }
    }

    /// 激活 Leader（Space 按下）
    pub fn activate(&mut self) {
        self.state = State::Pending {
            timestamp: Instant::now(),
        };
    }

    /// 处理下一个键：匹配组合或丢弃
    pub fn handle_next_key(&mut self, key: &KeyEvent, current_view: ViewType) -> LeaderResult {
        match self.state {
            State::Inactive => LeaderResult::NotActive,
            State::Pending { .. } => {
                let result = resolve_combo(key, current_view);
                self.state = State::Inactive;
                result
            }
        }
    }

    /// 检查超时，超时则自动清除
    pub fn tick(&mut self) -> bool {
        if let State::Pending { timestamp } = self.state {
            if timestamp.elapsed() >= self.timeout {
                self.state = State::Inactive;
                return true;
            }
        }
        false
    }

    pub fn is_active(&self) -> bool {
        matches!(self.state, State::Pending { .. })
    }

    pub fn clear(&mut self) {
        self.state = State::Inactive;
    }
}

fn resolve_combo(key: &KeyEvent, current_view: ViewType) -> LeaderResult {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return LeaderResult::Discarded;
    }
    match key.code {
        KeyCode::Char(c @ '1'..='7') => {
            let index = (c as usize) - ('1' as usize);
            let views = ViewType::all();
            if index < views.len() {
                LeaderResult::Combo(LeaderCombo::SwitchView(views[index]))
            } else {
                LeaderResult::Discarded
            }
        }
        KeyCode::Char('i') => LeaderResult::Combo(LeaderCombo::ToggleIntercept),
        KeyCode::Char('/') => LeaderResult::Combo(LeaderCombo::ToggleHelp),
        KeyCode::Char('r')
            if matches!(current_view, ViewType::History | ViewType::Details | ViewType::Intercept) =>
        {
            LeaderResult::Combo(LeaderCombo::Replay)
        }
        KeyCode::Char('f') => match current_view {
            ViewType::History => LeaderResult::Combo(LeaderCombo::Filter),
            ViewType::Details | ViewType::Replay => {
                LeaderResult::Combo(LeaderCombo::ToggleFullscreen)
            }
            _ => LeaderResult::Discarded,
        },
        KeyCode::Char('p') if current_view == ViewType::History => {
            LeaderResult::Combo(LeaderCombo::Bypass)
        }
        KeyCode::Char('s')
            if matches!(current_view, ViewType::Details | ViewType::Intercept | ViewType::Replay) =>
        {
            LeaderResult::Combo(LeaderCombo::ToggleDisplayMode)
        }
        _ => LeaderResult::Discarded,
    }
}
