//! Low-level text helpers shared by the parser, the matcher and the data generator.
//!
//! A *template* is a line with every number replaced by `#`. Values keep their order. A number
//! directly followed by a range in parentheses (advanced copy, `+52(48-55)`) is one value with a
//! range; a bare range (`(48-55)`, as in PoB's mod tables) is one placeholder with a range and no
//! rolled value.

/// One `#` placeholder of a template.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// The number written in the line, if any.
    pub value: Option<f64>,
    /// The range written next to it, if any.
    pub range: Option<(f64, f64)>,
}

/// A line turned into a template plus its placeholders, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Templated {
    pub template: String,
    pub tokens: Vec<Token>,
}

impl Templated {
    /// The rolled values, in order (placeholders without a value are skipped).
    pub fn values(&self) -> Vec<f64> {
        self.tokens.iter().filter_map(|t| t.value).collect()
    }
}

/// A character that glues to a following digit (so `x2` is not the number 2). ASCII only:
/// Traditional Chinese text writes numbers directly after characters (`附加9至16`).
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn starts_number(chars: &[char], i: usize) -> bool {
    if i > 0 && (is_word(chars[i - 1]) || chars[i - 1] == '.') {
        return false;
    }
    match chars.get(i) {
        Some(c) if c.is_ascii_digit() => true,
        Some('-') => matches!(chars.get(i + 1), Some(c) if c.is_ascii_digit()),
        _ => false,
    }
}

/// Parses `-?\d+(\.\d+)?` starting at `i`. Returns the value and the index after it.
fn parse_number(chars: &[char], i: usize) -> Option<(f64, usize)> {
    let mut j = i;
    if chars.get(j) == Some(&'-') {
        j += 1;
    }
    let digits_start = j;
    while j < chars.len() && chars[j].is_ascii_digit() {
        j += 1;
    }
    if j == digits_start {
        return None;
    }
    if j + 1 < chars.len() && chars[j] == '.' && chars[j + 1].is_ascii_digit() {
        j += 1;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
    }
    let s: String = chars[i..j].iter().collect();
    s.parse::<f64>().ok().map(|v| (v, j))
}

/// Parses `(a-b)` starting at the `(` at `i`. Returns `(a, b, index after ')')`.
fn parse_range(chars: &[char], i: usize) -> Option<(f64, f64, usize)> {
    if chars.get(i) != Some(&'(') {
        return None;
    }
    let (a, j) = parse_number(chars, i + 1)?;
    if chars.get(j) != Some(&'-') {
        return None;
    }
    let (b, k) = parse_number(chars, j + 1)?;
    if chars.get(k) != Some(&')') {
        return None;
    }
    Some((a, b, k + 1))
}

/// Replaces numbers and ranges by `#`. A leading `+` is kept in the template.
pub fn tokenize(line: &str) -> Templated {
    let chars: Vec<char> = line.chars().collect();
    let mut template = String::with_capacity(line.len());
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            if let Some((a, b, end)) = parse_range(&chars, i) {
                template.push('#');
                tokens.push(Token {
                    value: None,
                    range: Some((a, b)),
                });
                i = end;
                continue;
            }
        }
        if starts_number(&chars, i) {
            if let Some((v, end)) = parse_number(&chars, i) {
                if let Some((a, b, end2)) = parse_range(&chars, end) {
                    template.push('#');
                    tokens.push(Token {
                        value: Some(v),
                        range: Some((a, b)),
                    });
                    i = end2;
                    continue;
                }
                template.push('#');
                tokens.push(Token {
                    value: Some(v),
                    range: None,
                });
                i = end;
                continue;
            }
        }
        template.push(chars[i]);
        i += 1;
    }
    Templated { template, tokens }
}

/// Lookup form of a template: `+#` becomes `#`, whitespace is collapsed.
pub fn lookup_key(template: &str) -> String {
    let t = template.replace("+#", "#");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For a stat-list text: the lookup key with literal numbers also replaced by `#`, and for each
/// `#` of that key whether it was a placeholder (`None`) or a literal (`Some(n)`).
pub fn wild_key(text: &str) -> (String, Vec<Option<f64>>) {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut slots = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '#' {
            out.push('#');
            slots.push(None);
            i += 1;
            continue;
        }
        if starts_number(&chars, i) {
            if let Some((v, end)) = parse_number(&chars, i) {
                out.push('#');
                slots.push(Some(v));
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    (lookup_key(&out), slots)
}

/// All numbers in a free-text value (`101-187 (augmented)` gives 101 and 187).
pub fn numbers_in(s: &str) -> Vec<f64> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if starts_number(&chars, i) {
            if let Some((v, end)) = parse_number(&chars, i) {
                out.push(v);
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}
