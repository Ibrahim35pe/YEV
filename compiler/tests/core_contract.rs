//! The core's contract, held by the emitted text.
//!
//! `docs/bootstrap/core.md` states how the back end passes arguments, what a frame looks
//! like and what a call writes; this file compiles cases and reads the assembly back, so a
//! change to the emitter that moves a slot fails here rather than leaving the document
//! describing a program that is no longer emitted.
//!
//! Every case is compiled, lowered and assembled from one source in one test, so the text
//! a claim is read out of belongs to the tree the test ran on.

fn assembly_of(source_text: &str) -> String {
    let source = yev::Source::new("core.yev".to_string(), source_text.to_string());
    let compiled = yev::compile(&source).expect("the case compiles");
    let module = yev::lower_optimised(&compiled).expect("the case lowers");
    yev::native::assembly(&module).expect("the case assembles")
}

/// The body of one function in the emitted text, from its label to the label that closes it.
fn body_of(assembly: &str, label: &str) -> String {
    let start = assembly
        .find(&format!("\n{label}:\n"))
        .unwrap_or_else(|| panic!("{label} is emitted"));
    let rest = &assembly[start + 1..];
    let end = rest
        .find(&format!(".L{label}_end:"))
        .unwrap_or_else(|| panic!("{label} has an end label"));
    rest[..end].to_string()
}

/// Every frame offset a body reads or writes, as a byte count.
fn frame_offsets(body: &str) -> Vec<usize> {
    let mut offsets = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        if let Some(at) = line.find("(%rbp)") {
            let before = &line[..at];
            if let Some(start) = before.rfind([' ', ',', '$']) {
                let value = before[start + 1..].trim_start_matches('-');
                if let Ok(bytes) = value.parse::<usize>() {
                    if before[start + 1..].starts_with('-') {
                        offsets.push(bytes);
                    }
                }
            }
        }
    }
    offsets
}

/// The size a function reserves in its prologue, in bytes.
fn frame_size(body: &str) -> usize {
    for line in body.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("sub $") {
            if let Some(bytes) = rest.split(',').next() {
                return bytes.trim().parse().expect("a byte count");
            }
        }
    }
    panic!("a frame is reserved");
}

const POINT: &str = "struct Point { x: Int64, y: Int64 }\n\n\
fn sum(p: Point, n: Int64) -> Int64 {\n    return p.x + p.y + n;\n}\n\n\
let p: Point = Point(1, 2);\nlet total: Int64 = sum(p, 3);\nprint(int_text(total));\n";

const THREE_FIELDS: &str = "struct Point { x: Int64, y: Int64, z: Int64 }\n\n\
fn sum(p: Point, n: Int64) -> Int64 {\n    return p.x + p.y + p.z + n;\n}\n\n\
let p: Point = Point(1, 2, 3);\nlet total: Int64 = sum(p, 3);\nprint(int_text(total));\n";

#[test]
fn a_struct_argument_takes_its_field_count_and_one_slot_per_field() {
    // `Point { x, y }` is three slots - the count and the two fields - and `n` is one, so the
    // caller pushes four words and clears them afterwards.
    let assembly = assembly_of(POINT);
    let main = body_of(&assembly, "yev_main");
    let pushes = main.matches("push %rax").count();
    assert_eq!(
        pushes, 4,
        "two fields and a count plus one integer is four slots, and the caller pushes each"
    );
    assert!(
        main.contains("add $32, %rsp"),
        "the caller clears the four words it pushed"
    );

    // The three-field struct is four slots plus the integer's one.
    let assembly = assembly_of(THREE_FIELDS);
    let main = body_of(&assembly, "yev_main");
    assert_eq!(
        main.matches("push %rax").count(),
        5,
        "three fields and a count plus one integer is five slots"
    );
    assert!(
        main.contains("add $40, %rsp"),
        "the caller clears the five words it pushed"
    );
}

#[test]
fn the_callee_reads_its_arguments_from_sixteen_bytes_past_its_frame_pointer() {
    let assembly = assembly_of(THREE_FIELDS);
    let callee = body_of(&assembly, "yev_sum");
    for offset in [16, 24, 32, 40, 48] {
        assert!(
            callee.contains(&format!("mov {offset}(%rbp), %rax")),
            "argument slot {offset} is read from the caller's frame, and the callee reads it"
        );
    }
    assert!(
        !callee.contains("mov 8(%rbp), %rax"),
        "8(%rbp) is the return address, not an argument"
    );
}

#[test]
fn a_frame_reserves_every_slot_it_uses() {
    for case in [POINT, THREE_FIELDS] {
        let assembly = assembly_of(case);
        for label in ["yev_sum", "yev_main"] {
            let body = body_of(&assembly, label);
            let size = frame_size(&body);
            let deepest = frame_offsets(&body).into_iter().max().unwrap_or(0);
            assert!(
                deepest <= size,
                "{label} reserves {size} bytes and uses {deepest}: a slot outside the reserved \
                 frame is a slot another frame owns"
            );
            assert!(
                size % 8 == 0,
                "{label} reserves {size} bytes, which is not a whole number of slots"
            );
        }
    }
}

#[test]
fn the_task_pointer_is_saved_in_the_frames_first_slot() {
    let assembly = assembly_of(POINT);
    let body = body_of(&assembly, "yev_sum");
    let saved = body
        .find("mov yev_task(%rip), %rax")
        .expect("the task is read");
    let stored = body
        .find("mov %rax, -8(%rbp)")
        .expect("the task is saved in the first slot");
    assert!(
        saved < stored,
        "the task is read before it is saved, and it is saved at -8(%rbp)"
    );
}

#[test]
fn the_call_depth_is_counted_and_the_two_hundred_and_first_call_is_refused() {
    let assembly = assembly_of(POINT);
    for label in ["yev_sum", "yev_main"] {
        let body = body_of(&assembly, label);
        assert!(
            body.contains("mov yev_depth(%rip), %rcx")
                && body.contains("add $1, %rcx")
                && body.contains("mov %rcx, yev_depth(%rip)"),
            "{label} counts its own entry in yev_depth"
        );
        assert!(
            body.contains("cmp $201, %rcx") && body.contains(&format!("jae yev_depth_{label}")),
            "{label} refuses the call that would make the depth 201"
        );
        assert!(
            body.contains("sub $1, %rcx"),
            "{label} gives the depth back on the way out"
        );
    }
}

#[test]
fn a_call_answers_in_rax_and_the_caller_stores_it_where_the_value_lives() {
    let assembly = assembly_of(POINT);
    let main = body_of(&assembly, "yev_main");
    let call = main.find("call yev_sum").expect("the call is emitted");
    let after = &main[call..];
    let cleared = after
        .find("add $32, %rsp")
        .expect("the caller clears the arguments it pushed");
    let stored = after
        .find("mov %rax, -")
        .expect("the answer is stored in a slot");
    assert!(
        cleared < stored,
        "the arguments are cleared before the answer is stored, so the answer is not confused \
         with the last argument"
    );
}

#[test]
fn a_call_records_its_callee_the_length_of_its_name_and_the_line_it_is_written_on() {
    // The three words are the callee's name, the length of that name as written, and the
    // source line of the call - not an argument count. `sum` is three characters, and the
    // call in this case is on line 8.
    let assembly = assembly_of(POINT);
    let main = body_of(&assembly, "yev_main");
    assert!(
        main.contains("imul $24, %rax") && main.contains("lea yev_frames(%rip), %rcx"),
        "the call record is twenty-four bytes at the index of the current depth"
    );
    assert!(
        main.contains("lea yev_function_name_yev_sum(%rip), %rax")
            && main.contains("mov %rax, (%rcx)"),
        "the record names the callee"
    );
    assert!(
        main.contains("movq $3, 8(%rcx)"),
        "the record holds the length of the written name, and `sum` is three characters"
    );
    assert!(
        main.contains("movq $8, 16(%rcx)"),
        "the record holds the source line the call is written on - line 8 in this case"
    );
}

#[test]
fn every_syscall_reads_its_number_from_the_target_description() {
    // The seam is only a seam while every call reads its number from it. A literal that comes back
    // compiles, passes every behavioural test - the number is the same number - and quietly makes
    // the target description a comment. So the check is on the emitter's own text: find every
    // `syscall` the emitter writes, take the nearest `mov $..., %rax` before it, and require that
    // it names a description rather than a number.
    //
    // "Every" is the whole point, and it is why this tracks string state across the file rather
    // than looking at one line at a time. The emitter writes its runtime as one long literal, so
    // most calls sit alone on a line with no quote on it, and one - the `Release` close - is
    // written in the middle of a literal with its number and its branch around it. A check that
    // looked for lines *ending* in `syscall` saw 24 of the 25 and passed, and the site it could
    // not see was the one that needed a renamed binding to stop emitting `mov $true, %rax`.
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/native.rs"))
        .expect("the emitter's source is readable");
    let bytes = source.as_bytes();
    // Which bytes are inside a string literal: a quote opens one, a backslash escapes what follows,
    // and `//` outside a literal starts a comment that runs to the end of the line.
    let mut inside = vec![false; bytes.len()];
    let mut string = false;
    let mut comment = false;
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if comment {
            if byte == b'\n' {
                comment = false;
            }
        } else if string {
            if byte == b'\\' {
                at += 2;
                continue;
            } else if byte == b'"' {
                string = false;
            } else {
                inside[at] = true;
            }
        } else if byte == b'/' && at + 1 < bytes.len() && bytes[at + 1] == b'/' {
            comment = true;
        } else if byte == b'"' {
            string = true;
        }
        at += 1;
    }
    // The number of `syscall` instructions the emitter writes. A number rather than a floor, so
    // that a twenty-eighth call has to be looked at instead of absorbed by the check. The
    // twenty-sixth and twenty-seventh are the `write` and the `exit` of `yev_write_bytes`, which
    // a program writing bytes reaches instead of the `yev_write_handle` path, and the twenty-eighth
    // is the `exit` of `yev_write_check`, which stops a write to a descriptor opened for reading
    // before the call is made, and the twenty-ninth is the `exit` of the stop for a program that
    // would hold more files open than the tables have room to name.
    const CALLS: usize = 29;
    let line_of = |position: usize| source[..position].matches('\n').count() + 1;
    let mut described = 0;
    let mut literals: Vec<(usize, String)> = Vec::new();
    let mut orphan: Vec<usize> = Vec::new();
    let mut found_any = 0;
    for (position, _) in source.match_indices("syscall") {
        if !inside[position] {
            continue;
        }
        let start = source[..position]
            .rfind('\n')
            .map(|end| end + 1)
            .unwrap_or(0);
        let end = source[position..]
            .find('\n')
            .map(|offset| position + offset)
            .unwrap_or(bytes.len());
        let prefix = &source[start..position];
        // A `syscall` inside the emitted text's own comment is prose the program carries, not an
        // instruction the machine runs.
        if prefix.trim_start().starts_with('#') {
            continue;
        }
        found_any += 1;
        // The number is looked for first on the call's own line, because a call written inside a
        // longer literal carries its `mov` in that literal; then backwards, sixteen lines rather
        // than two, because `open` sets its number, reads the path's length and its flags, and two
        // branches reach the call through a label.
        let mut found = None;
        if let Some(before) = prefix.rfind("mov $") {
            let rest = &prefix[before + "mov $".len()..];
            if let Some(stop) = rest.find(", %rax") {
                found = Some(rest[..stop].to_string());
            }
        }
        if found.is_none() {
            let line = line_of(position);
            for back in (line.saturating_sub(17)..line.saturating_sub(1)).rev() {
                let text = source.lines().nth(back).unwrap_or("").trim();
                if let Some(rest) = text.strip_prefix("mov $") {
                    if let Some(number) = rest.strip_suffix(", %rax") {
                        found = Some(number.to_string());
                        break;
                    }
                }
            }
        }
        let _ = end;
        match found {
            Some(number) if number.starts_with('{') => described += 1,
            Some(number) => literals.push((line_of(position), number)),
            None => orphan.push(line_of(position)),
        }
    }
    assert!(
        orphan.is_empty(),
        "every `syscall` has the number it is made with written before it: these lines do not - \
         {orphan:?}"
    );
    assert!(
        literals.is_empty(),
        "a syscall number is written as a literal again instead of read from `X86_64_LINUX`: \
         {literals:?}"
    );
    assert_eq!(
        found_any, CALLS,
        "the emitter writes {CALLS} `syscall` instructions; this found {found_any}. A call added \
         or removed is a change to this count, not something the check absorbs."
    );
    assert_eq!(
        described, CALLS,
        "every one of the {CALLS} calls reads its number from the description: {described} do"
    );
}
