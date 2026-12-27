//! NexusOffice: equations as Office Math in a slide's text, so PowerPoint shows and edits them as
//! equations. The tree, its linear format and OMML are craft-math's; this adapts them to slides.
//!
//! craft-math writes the run properties of WordprocessingML (`w:rPr`), which a slide's schema
//! doesn't allow: inside `a14:m` they are DrawingML's (`a:rPr`).
//!
//! On the slide an equation is still one line of text ([`shown`]), not built up.

use craft_math::{math, omml};

const NS: &str = r#" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;
/// Longest equation typed, in bytes.
pub const MAX_TYPED: usize = 4096;

/// An equation for a slide's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Equation {
    /// `m:oMathPara` (on a line of its own) or `m:oMath`, declaring its namespace.
    pub omml: String,
    /// What the slide shows.
    pub shown: String,
}

/// What people type for symbols their keyboard lacks.
fn symbols(typed: &str) -> String {
    let mut s = typed.trim().to_owned();
    for (from, to) in [("sqrt", "√"), ("<=", "≤"), (">=", "≥"), ("!=", "≠"), ("+-", "±"), ("*", "·")] {
        s = s.replace(from, to);
    }
    let chars: Vec<char> = signed_scripts(&s);
    // "pi" as a word: not the letters inside another one.
    let letter = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| c.is_alphabetic());
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if c == 'p' && chars.get(i + 1) == Some(&'i') && !letter(i.checked_sub(1)) && !letter(Some(i + 2)) {
            out.push('π');
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// "x^-12" as "x^(-12)": a sign belongs to the exponent it starts.
fn signed_scripts(s: &str) -> Vec<char> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        out.push(c);
        i += 1;
        if !matches!(c, '^' | '_') || !matches!(chars.get(i), Some('+' | '-')) {
            continue;
        }
        let digits = chars.iter().skip(i + 1).take_while(|c| c.is_ascii_digit()).count();
        let letter = chars.get(i + 1).is_some_and(|c| c.is_alphabetic());
        let len = 1 + if digits == 0 { usize::from(letter) } else { digits };
        if len > 1 {
            out.push('(');
            out.extend(chars.iter().skip(i).take(len));
            out.push(')');
            i += len;
        }
    }
    out
}

/// The equation typed in the linear format ("x=(-b±√(b^2-4ac))/2a"), its letters `size` points
/// high. `None` when there is nothing in it, or it is longer than [`MAX_TYPED`].
pub fn typed(text: &str, own_line: bool, size: f64) -> Option<Equation> {
    if text.len() > MAX_TYPED {
        return None;
    }
    let nodes = math::parse_linear(&symbols(text));
    if nodes.is_empty() {
        return None;
    }
    let shown = raised(&math::to_linear(&nodes));
    let eq = math::Math { nodes, ..Default::default() };
    let xml = omml::write_str("", own_line, &eq, None);
    let tag = if own_line { "<m:oMathPara" } else { "<m:oMath" };
    let omml = drawing_props(&xml, size).replacen(tag, &format!("{tag}{NS}"), 1);
    (!shown.is_empty()).then_some(Equation { omml, shown })
}

/// The text to show for an equation read from a file: its linear form, where joining its letters
/// would turn a fraction or a power into something else. `None`: it can't be read.
pub(crate) fn shown(omml: &str) -> Option<String> {
    let nodes = omml::read_str(omml)?.nodes;
    let s = raised(&math::to_linear(&nodes));
    (!s.trim().is_empty()).then_some(s)
}

/// `w:rPr` elements as `a:rPr`.
fn drawing_props(xml: &str, size: f64) -> String {
    let size = if size.is_finite() { (size.clamp(1.0, 4000.0) * 100.0).round() as i64 } else { 1800 };
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some((before, after)) = rest.split_once("<w:rPr>") {
        out.push_str(before);
        let Some((props, tail)) = after.split_once("</w:rPr>") else { break };
        // Letters are italic unless their run's style says upright, as PowerPoint writes them.
        let run = before.rsplit_once("<m:r>").map_or("", |(_, r)| r);
        let upright = [r#"<m:sty m:val="p"/>"#, r#"<m:sty m:val="b"/>"#].iter().any(|sty| run.contains(sty));
        out.push_str(&format!(
            r#"<a:rPr lang="en-US" sz="{size}" b="{}" i="{}"><a:latin typeface="Cambria Math"/></a:rPr>"#,
            u8::from(props.contains("<w:b/>")),
            u8::from(!upright)
        ));
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// The small raised (or lowered) form of a character, where Unicode has one that fonts carry.
fn small(c: char, up: bool) -> Option<char> {
    let (from, to) = if up {
        ("0123456789+-ni", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻ⁿⁱ")
    } else {
        ("0123456789+-ni", "₀₁₂₃₄₅₆₇₈₉₊₋ₙᵢ")
    };
    // craft-math may give the minus sign for a hyphen.
    let c = if c == '−' { '-' } else { c };
    from.chars().zip(to.chars()).find(|(f, _)| *f == c).map(|(_, t)| t)
}

/// Simple powers and indices raised and lowered: "x^2" as "x²", "x^(-12)" as "x⁻¹²".
fn raised(linear: &str) -> String {
    let chars: Vec<char> = linear.chars().collect();
    let mut out = String::with_capacity(linear.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if matches!(c, '^' | '_')
            && let Some((script, len)) = script_at(chars.get(i + 1..).unwrap_or_default(), c == '^')
        {
            out.push_str(&script);
            i += 1 + len;
            // The linear format's separator after an exponent.
            if chars.get(i) == Some(&' ') {
                i += 1;
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The small form of the script `rest` starts with, and how many characters it took. `None`
/// when it has none, so its "^" or "_" stays.
fn script_at(rest: &[char], up: bool) -> Option<(String, usize)> {
    if rest.first() == Some(&'(') {
        let close = rest.iter().take(12).position(|c| *c == ')')?;
        let inside = rest.get(1..close).filter(|s| !s.is_empty())?;
        return Some((inside.iter().map(|c| small(*c, up)).collect::<Option<String>>()?, close + 1));
    }
    let digits = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    let len = digits.max(1);
    // "x^2.5" keeps its caret: a raised 2 followed by ".5" reads as x² times .5.
    if rest.get(len).is_some_and(|c| c.is_alphanumeric() || matches!(c, '.' | ',')) {
        return None;
    }
    let script = rest.get(..len)?.iter().map(|c| small(*c, up)).collect::<Option<String>>()?;
    Some((script, len))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_typed_equation_becomes_office_math_a_slide_may_hold() {
        let e = typed("x=(-b+-sqrt(b^2-4ac))/2a", true, 28.0).unwrap();
        assert!(e.omml.starts_with("<m:oMathPara xmlns:m="), "{}", e.omml);
        for part in ["<m:f>", "<m:rad>", "<m:sSup>", "±", r#"sz="2800" b="0" i="1""#, "Cambria Math"] {
            assert!(e.omml.contains(part), "{part}: {}", e.omml);
        }
        assert!(!e.omml.contains("<w:") && !e.omml.contains("</w:"), "{}", e.omml);
        assert_eq!(e.shown, "x=(-b±√(b²-4ac))/2a");
        assert_eq!(shown(&e.omml).as_ref(), Some(&e.shown), "reads back the same");
        assert!(typed("a", false, 18.0).unwrap().omml.starts_with("<m:oMath xmlns:m="));
    }

    #[test]
    fn powers_symbols_and_nothing() {
        let shown = |t: &str| typed(t, false, 18.0).map(|e| e.shown);
        assert_eq!(shown("a^2+b^2=c^2").as_deref(), Some("a²+b²=c²"));
        assert_eq!(shown("2pi r").map(|s| s.contains('π')), Some(true));
        assert_eq!(shown("spin").as_deref(), Some("spin"));
        assert_eq!(shown("x^-12+y^n*2").as_deref(), Some("x⁻¹²+yⁿ·2"));
        assert_eq!(shown("a^2.5").as_deref(), Some("a^2.5"));
        assert_eq!(shown("  "), None);
        assert_eq!(shown(&"x".repeat(MAX_TYPED + 1)), None);
        // Anything else typed gives something or nothing, and no panic.
        for t in ["^", "_^", "((((", "x^", "/", "√", "a^2.5", "\u{0}", "&<>\"'", "x_10^20"] {
            let _ = typed(t, true, f64::NAN);
        }
    }

    #[test]
    fn a_fraction_from_a_file_is_not_its_letters_run_together() {
        let f = format!("<m:oMath{NS}><m:f><m:num><m:r><m:t>1</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath>");
        assert_eq!(shown(&f).as_deref(), Some("1/2"));
        assert_eq!(shown("not xml"), None);
    }
}
