use crate::features::vim_editor::changes::range::Direction;
use crate::features::vim_editor::changes::changeset::Transaction;

/// 历史修订（基于 Helix Transaction 树形模型）
///
/// 每个修订存储增量变更（Transaction）及其逆（用于撤销），
/// 而非全量内容快照。parent/last_child 构成树形结构。
#[derive(Debug, Clone)]
pub struct Revision {
    /// 父修订索引（0 为根）
    pub parent: usize,
    /// 最新子修订索引（用于 redo）
    pub last_child: Option<usize>,
    /// 正向变更：从父状态转换到本状态
    pub transaction: Transaction,
    /// 逆向变更：从本状态回退到父状态（用于 undo）
    pub inversion: Transaction,
}

impl Revision {
    /// 创建根修订（空事务）
    pub fn root() -> Self {
        Self {
            parent: 0,
            last_child: None,
            transaction: Transaction::empty(),
            inversion: Transaction::empty(),
        }
    }

    /// 创建包含变更的新修订
    pub fn new(
        parent: usize,
        transaction: Transaction,
        inversion: Transaction,
    ) -> Self {
        Self {
            parent,
            last_child: None,
            transaction,
            inversion,
        }
    }
}

/// find/till 字符查找状态
#[derive(Debug, Clone, Copy)]
pub struct FindCharState {
    pub direction: Direction,
    pub inclusive: bool,
    pub extend: bool,
}
