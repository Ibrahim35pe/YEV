//! The emitter's spelling of a text, and YMA's.
//!
//! The back end writes the host's spelling - `%rax`, `$4`, `-8(%rbp)`, operands in the source's
//! order - and YMA is not: its registers carry no sigil, its immediates carry no `$`, and its
//! operands are the manual's order, destination first. This module is that difference and nothing
//! else.
//!
//! It is here, in the compiler, rather than in a test, because two readers of one text must not each
//! keep their own idea of what a line means. Anything that has to know what a line of emitted text
//! is - the byte counter behind the debug file's `at` lines, and the round-trip test that assembles
//! the text with both assemblers - reads it through `to_yma`.
//!
//! It is a stopgap with an owner: when the emitter writes YMA itself, this module loses its body and
//! the callers lose a call.

/// One operand of the host's spelling, as YMA writes it.
fn operand(text: &str) -> String {
    let text = text.trim().trim_start_matches('*');
    if let Some(register) = text.strip_prefix('%') {
        return register.to_string();
    }
    if let Some(immediate) = text.strip_prefix('$') {
        return immediate.to_string();
    }
    if let Some(open) = text.find('(') {
        let displacement = &text[..open];
        let inner = text[open + 1..].trim_end_matches(')');
        let parts: Vec<&str> = inner.split(',').collect();
        let base = parts.first().copied().unwrap_or("");
        let index = parts.get(1).copied().unwrap_or("");
        let scale = parts.get(2).copied().unwrap_or("");
        let mut out = String::from("[");
        if base == "rip" {
            out.push_str("rip");
            if !displacement.is_empty() {
                out.push('+');
                out.push_str(displacement);
            }
        } else {
            out.push_str(base.trim_start_matches('%'));
            if !index.is_empty() {
                out.push('+');
                out.push_str(index.trim_start_matches('%'));
                if !scale.is_empty() {
                    out.push('*');
                    out.push_str(scale);
                }
            }
            if !displacement.is_empty() {
                if displacement.starts_with('-') {
                    out.push_str(displacement);
                } else {
                    out.push('+');
                    out.push_str(displacement);
                }
            }
        }
        out.push(']');
        return out;
    }
    text.to_string()
}

/// A directive's arguments, with the sigils off: `.cfi_offset %rbp, -16` reads `rbp, -16`.
fn directive_arguments(text: &str) -> String {
    text.split(',')
        .map(|part| part.trim().trim_start_matches('%').trim_start_matches('$'))
        .collect::<Vec<&str>>()
        .join(", ")
}

/// The whole text, in YMA.
pub fn to_yma(assembly: &str) -> String {
    let mut out = String::new();
    for line in assembly.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('.') {
            // `.section .text.yev_runtime,"ax",@progbits` keeps its arguments as they are: the
            // parser reads the flags as a quoted string and the type as a type. `.ascii` does too,
            // because its argument is one quoted text and a comma inside it is part of the text.
            if let Some(rest) = trimmed.strip_prefix(".section ") {
                out.push_str(&format!("    .section {rest}\n"));
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix(".ascii ") {
                out.push_str(&format!("    .ascii {rest}\n"));
                continue;
            }
            let name = trimmed.split_whitespace().next().unwrap_or(trimmed);
            let rest = trimmed[name.len()..].trim();
            if rest.is_empty() {
                out.push_str(&format!("    {name}\n"));
            } else {
                out.push_str(&format!("    {name} {}\n", directive_arguments(rest)));
            }
            continue;
        }
        if trimmed.ends_with(':') {
            out.push_str(&format!("{trimmed}\n"));
            continue;
        }
        let (mnemonic, rest) = match trimmed.split_once(char::is_whitespace) {
            Some((mnemonic, rest)) => (mnemonic, rest.trim()),
            None => (trimmed, ""),
        };
        if mnemonic == "rep" {
            out.push_str(&format!("    rep {rest}\n"));
            continue;
        }
        let mut operands: Vec<String> = Vec::new();
        let mut depth = 0;
        let mut start = 0;
        for (index, character) in rest.char_indices() {
            match character {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    operands.push(operand(&rest[start..index]));
                    start = index + 1;
                }
                _ => {}
            }
        }
        if !rest.is_empty() {
            operands.push(operand(&rest[start..]));
        }
        operands.reverse();
        if operands.is_empty() {
            out.push_str(&format!("    {mnemonic}\n"));
        } else {
            out.push_str(&format!("    {mnemonic} {}\n", operands.join(", ")));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_yma;

    /// The reversal is not cosmetic: it decides which form `yma` matches, and the form decides the
    /// length. A translation that kept the emitter's order would still look right as text and would
    /// count the wrong number of bytes, which is the failure the slot map would inherit. So each case
    /// asserts the translated text, that it parses, and how many bytes it encodes to - the same
    /// number the host's `as` gives for the line the emitter wrote, which `tests/yma-lengths.txt`
    /// pins.
    #[test]
    fn the_translation_keeps_the_form_and_so_the_length() {
        for (emitter, yma, bytes) in [
            ("    mov %rax, -8(%rbp)", "mov [rbp-8], rax", 4),
            ("    sub $8, %rsp", "sub rsp, 8", 4),
            ("    mov (%rcx), %rax", "mov rax, [rcx]", 3),
        ] {
            let translated = to_yma(&format!("{emitter}\n"));
            assert_eq!(
                translated.trim(),
                yma,
                "the operands are the manual's order"
            );
            let parsed = crate::yma::parse(&translated).expect("the translated line is YMA");
            let mut counted = 0;
            for item in &parsed.items {
                if let crate::yma::Item::Instruction(instruction) = item {
                    counted += crate::yma::encode(instruction).bytes.len();
                }
            }
            assert_eq!(counted, bytes, "`{yma}` encodes to {bytes} bytes");
        }
    }
}
