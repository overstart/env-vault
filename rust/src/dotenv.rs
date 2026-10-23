//! canonical 明文格式：每行 `NAME='value'`，POSIX 单引号转义；物理换行允许出现在引号内。
//! 该文件同时是 sh 脚本、systemd EnvironmentFile、environment.d 的合法输入。

use anyhow::{bail, Result};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KV {
    pub name: String,
    pub value: String,
}

const fn is_name_start(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic()
}
const fn is_name_char(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric()
}

struct Cursor<'a> {
    s: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, pos: 0 }
    }
    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }
    fn eat(&mut self, lit: &str) -> bool {
        if self.rest().starts_with(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }
    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
    }
    fn skip_line_spaces(&mut self) {
        // 行内空白（不含换行）
        while matches!(self.peek(), Some(' ' | '\t' | '\r')) {
            self.pos += 1;
        }
    }
    fn at_line_end(&self) -> bool {
        matches!(self.peek(), None | Some('\n'))
    }
}

/// 解析 dotenv 文本；同时接受 `export NAME=...` 与裸 `NAME=...`。
pub fn parse_dotenv(text: &str) -> Result<Vec<KV>> {
    let mut cur = Cursor::new(text);
    let mut out = Vec::new();
    loop {
        cur.skip_line_spaces();
        match cur.peek() {
            None => break,
            Some('\n') => {
                cur.pos += 1;
                continue;
            }
            Some('#') => {
                while let Some(c) = cur.bump() {
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            _ => {}
        }
        if cur.rest().starts_with("export") {
            let after = cur.rest()["export".len()..].chars().next();
            if matches!(after, Some(' ' | '\t')) {
                cur.pos += "export".len();
                cur.skip_spaces();
            }
        }
        // NAME
        let name_start = cur.pos;
        match cur.bump() {
            Some(c) if is_name_start(c) => {}
            Some(c) => bail!("非法变量名（首字符 {c:?}）: {}", cur.rest().lines().next().unwrap_or("")),
            None => bail!("意外的文件结尾"),
        }
        while let Some(c) = cur.peek() {
            if is_name_char(c) {
                cur.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let name = cur.s[name_start..cur.pos].to_string();
        cur.skip_spaces();
        if !cur.eat("=") {
            bail!("变量 {name} 后缺少 '='");
        }
        cur.skip_spaces();
        let (value, next) = parse_value(cur.s, cur.pos)?;
        cur.pos = next;
        out.push(KV { name, value });
    }
    Ok(out)
}

/// 从 `start` 处解析一个值（支持单/双引号、裸值），返回值与消费后的位置。
/// 单引号内识别 POSIX 惯用的 `'\''` 转义；允许物理换行。
fn parse_value(s: &str, start: usize) -> Result<(String, usize)> {
    let mut cur = Cursor { s, pos: start };
    cur.skip_spaces();
    let mut value = String::new();
    match cur.peek() {
        Some('\'') => {
            cur.pos += 1;
            loop {
                match cur.peek() {
                    None => bail!("单引号未闭合"),
                    // '\'' 序列：结束引号、反斜杠转义引号、重新开引号
                    Some('\'') => {
                        if cur.rest().starts_with("'\\''") {
                            value.push('\'');
                            cur.pos += "'\\''".len();
                        } else {
                            cur.pos += 1;
                            break;
                        }
                    }
                    Some(c) => {
                        value.push(c);
                        cur.pos += c.len_utf8();
                    }
                }
            }
            // 右引号之后到行尾忽略空白
            cur.skip_line_spaces();
            if let Some('#') = cur.peek() {
                while let Some(c) = cur.bump() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            if !cur.at_line_end() {
                bail!("右引号后存在意外字符: {}", cur.rest().lines().next().unwrap_or(""));
            }
        }
        Some('"') => {
            cur.pos += 1;
            loop {
                match cur.bump() {
                    None => bail!("双引号未闭合"),
                    Some('"') => break,
                    Some('\\') => match cur.bump() {
                        Some('n') => value.push('\n'),
                        Some('t') => value.push('\t'),
                        Some('r') => value.push('\r'),
                        Some(c) => value.push(c),
                        None => bail!("转义序列未完成"),
                    },
                    Some(c) => value.push(c),
                }
            }
            cur.skip_line_spaces();
            if !cur.at_line_end() {
                bail!("右引号后存在意外字符: {}", cur.rest().lines().next().unwrap_or(""));
            }
        }
        _ => {
            // 裸值：读到行尾；允许 ` # 注释`
            let mut raw = String::new();
            loop {
                match cur.peek() {
                    None | Some('\n') => break,
                    Some(' ') | Some('\t') => {
                        let ahead = &cur.rest()[1..];
                        let trimmed = ahead.trim_start_matches([' ', '\t']);
                        if trimmed.starts_with('#') {
                            break;
                        }
                        raw.push(cur.bump().unwrap());
                    }
                    Some('\r') => {
                        cur.pos += 1;
                    }
                    Some(c) => {
                        raw.push(c);
                        cur.pos += c.len_utf8();
                    }
                }
            }
            value = raw.trim_end().to_string();
        }
    }
    if cur.peek() == Some('\n') {
        cur.pos += 1;
    }
    Ok((value, cur.pos))
}

/// 解析旧版 fish 行：`set [-gx ...] NAME 'value'`，值可为跨行单引号串。
pub fn parse_fish_lines(text: &str) -> Result<Vec<KV>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < text.len() {
        let line_end = text[pos..].find('\n').map(|i| pos + i).unwrap_or(text.len());
        let line = &text[pos..line_end];
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            pos = if line_end < text.len() { line_end + 1 } else { text.len() };
            continue;
        }
        if let Some(kv) = parse_fish_record(trimmed) {
            let indent = line.len() - trimmed.len();
            let value_start = pos + indent + kv.value_offset;
            let (value, next) = parse_value(text, value_start)?;
            out.push(KV { name: kv.name, value });
            pos = next;
        } else {
            // 非 fish 记录的续行/杂行：跳过（正常情况下值已被 parse_value 的跨行逻辑消费）
            pos = if line_end < text.len() { line_end + 1 } else { text.len() };
        }
    }
    Ok(out)
}

struct FishHead {
    name: String,
    value_offset: usize,
}

fn parse_fish_record(line: &str) -> Option<FishHead> {
    // 手动分词并记录字节偏移，避免子串误匹配
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut token_starts = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && bytes[i] != b' ' && bytes[i] != b'\t' {
            i += 1;
        }
        token_starts.push(start..i);
    }
    let first = token_starts.first()?;
    if &line[first.clone()] != "set" {
        return None;
    }
    let name_range = token_starts[1..]
        .iter()
        .find(|r| !line[r.start..r.end].starts_with('-'))?;
    let name = &line[name_range.clone()];
    let mut chars = name.chars();
    if !matches!(chars.next(), Some(c) if is_name_start(c)) || !chars.all(is_name_char) {
        return None;
    }
    Some(FishHead {
        name: name.to_string(),
        value_offset: name_range.end,
    })
}

pub fn check_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if is_name_start(c)) && chars.all(is_name_char)
}

pub fn quote_posix(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for part in value.split('\'') {
        out.push_str(part);
        out.push_str("'\\''");
    }
    // 末尾会多一组，去掉（split 末尾总产生一个片段）
    out.truncate(out.len() - "'\\''".len());
    out.push('\'');
    out
}

pub fn render_dotenv(pairs: &[KV]) -> String {
    let mut s = String::new();
    for kv in pairs {
        s.push_str(&kv.name);
        s.push('=');
        s.push_str(&quote_posix(&kv.value));
        s.push('\n');
    }
    s
}

pub fn render_sh(pairs: &[KV]) -> String {
    let mut s = String::new();
    for kv in pairs {
        s.push_str("export ");
        s.push_str(&kv.name);
        s.push('=');
        s.push_str(&quote_posix(&kv.value));
        s.push('\n');
    }
    s
}

pub fn render_fish(pairs: &[KV]) -> String {
    let mut s = String::new();
    for kv in pairs {
        s.push_str("set -gx ");
        s.push_str(&kv.name);
        s.push(' ');
        s.push_str(&quote_posix(&kv.value));
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_special_chars() {
        let cases = [
            ("FOO", "bar"),
            ("EMPTY", ""),
            ("SPACE", "a b c"),
            ("SQUOTE", "it's"),
            ("DQUOTE", r#"say "hi""#),
            ("DOLLAR", "$HOME ${X} $(touch pwned)"),
            ("BACKSLASH", r"C:\temp\foo"),
            ("MULTI", "line1\nline2\nline3"),
            ("HASH", "a # b"),
        ];
        let kvs: Vec<KV> = cases
            .iter()
            .map(|(n, v)| KV {
                name: n.to_string(),
                value: v.to_string(),
            })
            .collect();
        let text = render_dotenv(&kvs);
        let parsed = parse_dotenv(&text).unwrap();
        assert_eq!(parsed.len(), kvs.len());
        for (want, got) in kvs.iter().zip(parsed) {
            assert_eq!(want, &got);
        }
    }

    #[test]
    fn parses_export_and_comments_and_double_quotes() {
        let text = "# c\n\nexport A=1\nB=\"x\\ny\"\nC='l\\$'\n";
        let kvs = parse_dotenv(text).unwrap();
        assert_eq!(kvs[0].name, "A");
        assert_eq!(kvs[0].value, "1");
        assert_eq!(kvs[1].value, "x\ny");
        assert_eq!(kvs[2].value, "l\\$");
    }

    #[test]
    fn malicious_content_is_literal() {
        let text = "FOO='$(touch /tmp/pwned)'\n";
        let kvs = parse_dotenv(text).unwrap();
        assert_eq!(kvs[0].value, "$(touch /tmp/pwned)");
    }

    #[test]
    fn parses_old_fish_lines() {
        let text = "# header\nset -gx FOO 'bar'\nset -gx SEC 'it'\\''s'\n";
        let kvs = parse_fish_lines(text).unwrap();
        assert_eq!(kvs[0].name, "FOO");
        assert_eq!(kvs[0].value, "bar");
        assert_eq!(kvs[1].name, "SEC");
        assert_eq!(kvs[1].value, "it's");
    }

    #[test]
    fn name_validation() {
        assert!(check_name("FOO_BAR1"));
        assert!(!check_name("1FOO"));
        assert!(!check_name("a-b"));
    }
}
