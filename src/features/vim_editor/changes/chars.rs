use crate::features::vim_editor::word_utils;

#[derive(Debug, Eq, PartialEq)]
pub enum CharCategory {
    Whitespace,
    Eol,
    Word,
    Punctuation,
}

#[inline]
pub fn categorize_char(ch: char) -> CharCategory {
    if char_is_line_ending(ch) {
        CharCategory::Eol
    } else if ch.is_whitespace() {
        CharCategory::Whitespace
    } else if word_utils::is_short_word_char(ch) {
        CharCategory::Word
    } else {
        CharCategory::Punctuation
    }
}

#[inline]
pub fn char_is_line_ending(ch: char) -> bool {
    ch == '\n'
}

/// 判断两个字符之间是否是单词边界（短单词模式）
/// 当两个字符的分类不同时就是边界
#[inline]
pub fn is_word_boundary(a: char, b: char) -> bool {
    categorize_char(a) != categorize_char(b)
}

/// 判断两个字符之间是否是单词边界（长单词模式）
/// Word 和 Punctuation 被视为同一类
#[inline]
pub fn is_long_word_boundary(a: char, b: char) -> bool {
    match (categorize_char(a), categorize_char(b)) {
        (CharCategory::Word, CharCategory::Punctuation)
        | (CharCategory::Punctuation, CharCategory::Word) => false,
        (a, b) if a != b => true,
        _ => false,
    }
}
