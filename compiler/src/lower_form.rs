//! The lowering written down (`docs/bootstrap/lower.md`).
//!
//! The fourth item of phase 13 is the lowering and the back end written in YEV, and it is held to
//! Stage 0's the way the lexer is held to its tokens and the checker to its types: both sides write
//! the same lines and a test compares them a line at a time. This is the form Stage 0 writes.
//!
//! One line a node, a fact as lowercase hex where it is text, and the source range the lowering
//! emitted the instruction from in bytes at the end of the line. A function's header names its
//! parameters, its result and the names it binds; a block's header names the block and the range it
//! covers, which is the smallest range around the instructions in it.

use crate::yir::{Block, Constant, Function, Inst, Module, Op, Type, ValueId};

/// A text fact, as the form writes it.
fn hex(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// A value, as an instruction names it.
fn value(id: ValueId) -> String {
    format!("v{}", id.0)
}

/// A list of values, joined the way a call's arguments are written.
fn values(ids: &[ValueId]) -> String {
    if ids.is_empty() {
        return "()".to_string();
    }
    let written: Vec<String> = ids.iter().map(|id| value(*id)).collect();
    format!("({})", written.join(","))
}

/// An operator, as the source writes it.
fn operator(op: Op) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Rem => "%",
        Op::Eq => "==",
        Op::NotEq => "!=",
        Op::Lt => "<",
        Op::Le => "<=",
    }
}

/// A constant, with its value and the type it has.
fn constant(value: &Constant) -> String {
    match value {
        Constant::Int(number) => format!("int {number}"),
        Constant::Float(number) => format!("float {number:?}"),
        Constant::Bool(flag) => format!("bool {flag}"),
        Constant::Unit => "unit".to_string(),
        Constant::Str(text) => format!("str {}", hex(text)),
    }
}

/// The instruction, without its position: its op, its result and its operands.
fn instruction(inst: &Inst) -> String {
    match inst {
        Inst::Const {
            dst,
            value: constant_value,
        } => {
            format!("{} const {}", value(*dst), constant(constant_value))
        }
        Inst::Bin {
            dst, op, lhs, rhs, ..
        } => format!(
            "{} bin {} {} {}",
            value(*dst),
            operator(*op),
            value(*lhs),
            value(*rhs)
        ),
        Inst::Param { dst, index } => format!("{} param {index}", value(*dst)),
        Inst::Call {
            dst,
            function,
            args,
            offset,
            line,
        } => format!(
            "{} call {} {} offset {offset} line {line}",
            value(*dst),
            hex(function),
            values(args)
        ),
        Inst::Spawn {
            dst,
            function,
            offset,
            line,
        } => format!(
            "{} spawn {} offset {offset} line {line}",
            value(*dst),
            hex(function)
        ),
        Inst::Join { value: task } => format!("join {}", value(*task)),
        Inst::Print { values: printed } => format!("print {}", values(printed)),
        Inst::Copy { dst, value: source } => format!("{} copy {}", value(*dst), value(*source)),
        Inst::Build { dst, name, fields } => {
            format!("{} build {} {}", value(*dst), hex(name), values(fields))
        }
        Inst::Field {
            dst,
            value: whole,
            index,
        } => {
            format!("{} field {} {index}", value(*dst), value(*whole))
        }
        Inst::List {
            dst,
            ty,
            values: items,
        } => format!(
            "{} list {} {}",
            value(*dst),
            hex(&ty.written()),
            values(items)
        ),
        Inst::Length { dst, value: whole } => {
            format!("{} length {}", value(*dst), value(*whole))
        }
        Inst::TextLength { dst, value: text } => {
            format!("{} text_length {}", value(*dst), value(*text))
        }
        Inst::TextByte {
            dst,
            text,
            position,
        } => format!(
            "{} text_byte {} {}",
            value(*dst),
            value(*text),
            value(*position)
        ),
        Inst::ReadBytes { dst, path } => format!("{} read_bytes {}", value(*dst), value(*path)),
        Inst::Open { dst, path, create } => {
            format!("{} open {} create {create}", value(*dst), value(*path))
        }
        Inst::ReadText { dst, file } => format!("{} read_text {}", value(*dst), value(*file)),
        Inst::WriteBytes { file, bytes } => {
            format!("write_bytes {} {}", value(*file), value(*bytes))
        }
        Inst::WriteText { file, text } => {
            format!("write_text {} {}", value(*file), value(*text))
        }
        Inst::Release { file, close } => format!("release {} close {close}", value(*file)),
        Inst::IntText { dst, value: number } => {
            format!("{} int_text {}", value(*dst), value(*number))
        }
        Inst::FloatText { dst, value: number } => {
            format!("{} float_text {}", value(*dst), value(*number))
        }
        Inst::FloatParse { dst, text } => format!("{} float_parse {}", value(*dst), value(*text)),
        Inst::TextSlice {
            dst,
            text,
            from,
            to,
        } => format!(
            "{} text_slice {} {} {}",
            value(*dst),
            value(*text),
            value(*from),
            value(*to)
        ),
        Inst::At {
            dst,
            value: whole,
            index,
        } => format!("{} at {} {}", value(*dst), value(*whole), value(*index)),
        Inst::Subsequence {
            dst,
            ty,
            list,
            from,
            to,
        } => format!(
            "{} subsequence {} {} {} {}",
            value(*dst),
            hex(&ty.written()),
            value(*list),
            value(*from),
            value(*to)
        ),
        Inst::Append {
            dst,
            value: list,
            element,
            ..
        } => format!(
            "{} append {} {}",
            value(*dst),
            value(*list),
            value(*element)
        ),
        Inst::Set {
            dst,
            ty,
            values: items,
        } => format!(
            "{} set {} {}",
            value(*dst),
            hex(&ty.written()),
            values(items)
        ),
        Inst::Func { dst, ty, name } => {
            format!("{} func {} {}", value(*dst), hex(&ty.written()), hex(name))
        }
        Inst::Closure {
            dst,
            ty,
            name,
            captures,
        } => format!(
            "{} closure {} {} {}",
            value(*dst),
            hex(&ty.written()),
            hex(name),
            values(captures)
        ),
        Inst::CallValue {
            dst,
            ty,
            callee,
            args,
            offset,
            line,
        } => format!(
            "{} call_value {} {} {} offset {offset} line {line}",
            value(*dst),
            hex(&ty.written()),
            value(*callee),
            values(args)
        ),
        Inst::SetHas {
            dst,
            set,
            value: element,
        } => format!(
            "{} set_has {} {}",
            value(*dst),
            value(*set),
            value(*element)
        ),
        Inst::SetValues { dst, set } => format!("{} set_values {}", value(*dst), value(*set)),
        Inst::Map {
            dst,
            ty,
            keys,
            values: entries,
        } => format!(
            "{} map {} {} {}",
            value(*dst),
            hex(&ty.written()),
            values(keys),
            values(entries)
        ),
        Inst::MapGet { dst, ty, map, key } => format!(
            "{} map_get {} {} {}",
            value(*dst),
            hex(&ty.written()),
            value(*map),
            value(*key)
        ),
        Inst::MapHas { dst, map, key } => {
            format!("{} map_has {} {}", value(*dst), value(*map), value(*key))
        }
        Inst::MapKeys { dst, map } => format!("{} map_keys {}", value(*dst), value(*map)),
        Inst::MapValues { dst, map } => format!("{} map_values {}", value(*dst), value(*map)),
        Inst::Range { dst, from, to } => {
            format!("{} range {} {}", value(*dst), value(*from), value(*to))
        }
        Inst::RangeFrom { dst, value: from } => {
            format!("{} range_from {}", value(*dst), value(*from))
        }
        Inst::RangeTo { dst, value: to } => format!("{} range_to {}", value(*dst), value(*to)),
        Inst::Tuple { dst, values: items } => format!("{} tuple {}", value(*dst), values(items)),
        Inst::Element {
            dst,
            value: tuple,
            index,
        } => {
            format!("{} element {} {index}", value(*dst), value(*tuple))
        }
        Inst::Some { dst, value: inner } => format!("{} some {}", value(*dst), value(*inner)),
        Inst::None { dst, ty } => format!("{} none {}", value(*dst), hex(&ty.written())),
        Inst::IsSome { dst, value: inner } => {
            format!("{} is_some {}", value(*dst), value(*inner))
        }
        Inst::Unwrap { dst, value: inner } => format!("{} unwrap {}", value(*dst), value(*inner)),
        Inst::Convert {
            dst,
            value: inner,
            to,
        } => format!(
            "{} convert {} {}",
            value(*dst),
            value(*inner),
            hex(&to.written())
        ),
        Inst::Not { dst, value: inner } => format!("{} not {}", value(*dst), value(*inner)),
        Inst::Case {
            dst,
            enumeration,
            case,
            fields,
        } => format!(
            "{} case {} {} {}",
            value(*dst),
            hex(enumeration),
            hex(case),
            values(fields)
        ),
        Inst::IsCase {
            dst,
            value: whole,
            case,
        } => format!("{} is_case {} {}", value(*dst), value(*whole), hex(case)),
        Inst::CaseField {
            dst,
            value: whole,
            case,
            index,
        } => format!(
            "{} case_field {} {} {index}",
            value(*dst),
            value(*whole),
            hex(case)
        ),
        Inst::Phi { dst, ty, incoming } => {
            let edges: Vec<String> = incoming
                .iter()
                .map(|(block, from)| format!("b{}:{}", block.0, value(*from)))
                .collect();
            format!(
                "{} phi {} ({})",
                value(*dst),
                hex(&ty.written()),
                edges.join(",")
            )
        }
        Inst::Jump { target } => format!("jump b{}", target.0),
        Inst::Branch {
            cond,
            then_block,
            else_block,
        } => format!(
            "branch {} b{} b{}",
            value(*cond),
            then_block.0,
            else_block.0
        ),
        Inst::Trap { reason } => format!("trap {}", hex(reason)),
        Inst::Panic {
            message,
            offset,
            assertion,
        } => format!(
            "panic {} offset {offset} assertion {assertion}",
            value(*message)
        ),
        Inst::Return { value: returned } => match returned {
            Some(id) => format!("return {}", value(*id)),
            None => "return".to_string(),
        },
    }
}

/// The range a block covers: the smallest range around the instructions in it, which is what the
/// form writes when a block has no range of its own.
fn block_range(block: &Block) -> (usize, usize) {
    let mut start = usize::MAX;
    let mut end = 0usize;
    for span in &block.spans {
        if span.start < start {
            start = span.start;
        }
        if span.end > end {
            end = span.end;
        }
    }
    if start == usize::MAX {
        (0, 0)
    } else {
        (start, end)
    }
}

/// A function's header, the names it binds, and its blocks.
fn function(function: &Function, out: &mut String) {
    let params: Vec<String> = function.params.iter().map(Type::written).collect();
    out.push_str(&format!(
        "fn {} params ({}) result {}\n",
        hex(&function.name),
        params.join(", "),
        function.result.written()
    ));
    for variable in &function.variables {
        out.push_str(&format!(
            "  local {} {} {}\n",
            hex(&variable.name),
            hex(&variable.ty.written()),
            value(variable.value)
        ));
    }
    for block in &function.blocks {
        let (start, end) = block_range(block);
        out.push_str(&format!("  block {} {start}..{end}\n", block.id.0));
        for (position, inst) in block.insts.iter().enumerate() {
            let span = block
                .spans
                .get(position)
                .map(|span| format!("{}..{}", span.start, span.end))
                .unwrap_or_else(|| "none".to_string());
            out.push_str(&format!("    {} {span}\n", instruction(inst)));
        }
    }
}

/// The module, as the form writes it.
pub fn write_module(module: &Module) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "module structs {} enums {} functions {}\n",
        module.structs.len(),
        module.enums.len(),
        module.functions.len()
    ));
    for structure in &module.structs {
        let fields: Vec<String> = structure
            .fields
            .iter()
            .map(|(name, ty)| format!("{}:{}", hex(name), hex(&ty.written())))
            .collect();
        out.push_str(&format!(
            "struct {} fields ({})\n",
            hex(&structure.name),
            fields.join(",")
        ));
    }
    for enumeration in &module.enums {
        let cases: Vec<String> = enumeration
            .cases
            .iter()
            .map(|(name, fields)| {
                let written: Vec<String> = fields.iter().map(|ty| hex(&ty.written())).collect();
                format!("{}:({})", hex(name), written.join(","))
            })
            .collect();
        out.push_str(&format!(
            "enum {} cases ({})\n",
            hex(&enumeration.name),
            cases.join(",")
        ));
    }
    for lowered in &module.functions {
        function(lowered, &mut out);
    }
    out
}
