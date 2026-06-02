/// 绕过主机条目（自动 Forward，不记录 History）
#[derive(Debug, Clone)]
pub struct BypassHostEntry {
    pub host: String,
    pub active: bool,
}
