# Phase 7 complete: modules, packages and the build system

Each row names what part 05 §5.6 requires, the command that checks it, and what the
command printed.

| Requirement | Command | Result |
| --- | --- | --- |
| The workspace builds with no warnings | `cargo build --all-targets` | `Finished` |
| The lints are clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no output |
| The library tests pass | `cargo test --lib` | `test result: ok. 108 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` |
| The conformance suite passes | `cargo test --test conformance` | `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out` |
| `yev.toml` declares a name and an entry | `cargo test --test project a_manifest_declares_a_name_and_an_entry` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A manifest ignores comments and blank lines | `cargo test --test project a_manifest_ignores_comments_and_blank_lines` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A key this compiler does not read is refused | `cargo test --test project a_key_this_compiler_does_not_read_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A key written twice is refused | `cargo test --test project a_key_written_twice_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A manifest without a name or an entry is refused | `cargo test --test project a_missing_name_or_entry_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A value that is not quoted is refused | `cargo test --test project a_value_that_is_not_quoted_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A comment after a value is not part of the value | `cargo test --test project a_comment_after_a_value_is_not_part_of_the_value` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A name that is not a package name is refused | `cargo test --test project a_name_that_is_not_a_package_name_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| An entry that leaves the project is refused | `cargo test --test project an_entry_that_leaves_the_project_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| An entry is a module under the source root | `cargo test --test project an_entry_is_a_module_under_the_source_root` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A manifest whose entry is not a file is refused | `cargo test --test project a_manifest_whose_entry_is_not_a_file_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A module is named by its path | `cargo test --test project a_module_is_named_by_its_path` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A name that is not a module name is refused | `cargo test --test project a_name_that_is_not_a_module_name_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A symbolic link where a module is expected is refused | `cargo test --test project a_symbolic_link_where_a_module_is_expected_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A source root that is a link is refused | `cargo test --test project a_source_root_that_is_a_link_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A project of several modules runs the entry and sees every module | `cargo test --test project a_project_of_several_modules_runs_the_entry_and_sees_every_module` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| An error in a module points at that module's file | `cargo test --test project an_error_in_a_module_points_at_that_modules_file` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| An error in the last module names that module and not the first | `cargo test --test project an_error_in_the_last_module_names_that_module_and_not_the_first` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| An unterminated module is reported against itself | `cargo test --test project an_unterminated_module_is_reported_against_itself` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A statement in a module other than the entry is refused | `cargo test --test project a_statement_in_a_module_other_than_the_entry_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A statement in another module points at that statement | `cargo test --test project a_statement_in_another_module_points_at_that_statement` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A project whose entry is not one of its modules is refused | `cargo test --test project a_project_whose_entry_is_not_one_of_its_modules_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A panic frame names the file of the call | `cargo test --test project a_panic_frame_names_the_file_of_the_call` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A project resolves the three import forms | `cargo test --test project a_project_resolves_the_three_import_forms` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| Two modules may declare one name and each call its own | `cargo test --test project two_modules_may_declare_one_name_and_each_call_its_own` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A name that arrives twice is refused in a project | `cargo test --test project a_name_that_arrives_twice_is_refused_in_a_project` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A private declaration in another module is refused | `cargo test --test project a_private_declaration_in_another_module_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A private declaration is reachable from its own module | `cargo test --test project a_private_declaration_is_reachable_from_its_own_module` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A private name taken by a selective import is refused | `cargo test --test project a_private_name_taken_by_a_selective_import_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A sealed trait implemented in another module is refused | `cargo test --test project a_sealed_trait_implemented_in_another_module_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A sealed trait implemented where it is declared is accepted | `cargo test --test project a_sealed_trait_implemented_where_it_is_declared_is_accepted` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| An enum in a project declares and matches its cases | `cargo test --test project an_enum_in_a_project_declares_and_matches_its_cases` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| An enum in a module declares and matches its cases | `cargo test --test project an_enum_in_a_module_declares_and_matches_its_cases` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A case imported from another module is a pattern and not a binding | `cargo test --test project a_case_imported_from_another_module_is_a_pattern_and_not_a_binding` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.02s` |
| Two modules may each declare a case with one name | `cargo test --test project two_modules_may_each_declare_a_case_with_one_name` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A private enum's case is not reachable from another module | `cargo test --test project a_private_enums_case_is_not_reachable_from_another_module` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.00s` |
| A qualified name reaches a generic function and a constructor | `cargo test --test project a_qualified_name_reaches_a_generic_function_and_a_constructor` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A top-level `let` hides an import | `cargo test --test project a_top_level_let_hides_an_import` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.01s` |
| A module graph refuses a cycle with the chain named | `cargo test --test modules a_cycle_is_refused_with_the_chain_named` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.01s` |
| A module graph refuses an import of a module the project does not hold | `cargo test --test modules an_import_of_a_module_the_project_does_not_hold_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s` |
| A module graph builds a module after the modules it imports | `cargo test --test modules a_module_is_built_after_the_modules_it_imports` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s` |
| A module graph's order does not depend on the order the files were given | `cargo test --test modules the_order_does_not_depend_on_the_order_the_files_were_given` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.02s` |
| A module graph refuses a module that imports itself | `cargo test --test modules a_module_that_imports_itself_is_a_cycle` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s` |
| A module graph refuses two sources with one name | `cargo test --test modules two_sources_with_one_name_are_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s` |
| The three import forms name what they bring | `cargo test --test modules the_three_import_forms_name_what_they_bring` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s` |
| Every module's names mean one thing once linked | `cargo test --test link a_module_that_is_not_the_entry_has_a_namespace_of_its_own` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s` |
| A name that arrives twice is refused by the linker | `cargo test --test link a_name_that_arrives_twice_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s` |
| A name the other module does not declare is refused | `cargo test --test link a_name_a_module_does_not_declare_is_refused` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s` |
| An imported name the module also declares points at the import | `cargo test --test link an_imported_name_the_module_also_declares_points_at_the_import` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.00s` |
| A file on its own cannot import | `./target/debug/yev check tests/conformance/cases/a_file_on_its_own_cannot_import.yev` | "error[YEV3125]: `import domain.User` names another module, and a file on its own has no other file: a project is built with `yev run <dir>`" |
| The formatting is what `cargo fmt` writes | `cargo fmt --all --check` | exit 0, no output |
| Every example runs | `bash tools/run-examples.sh` | `6 examples passed.` |
| The conformance suite holds 327 case programs | `ls tests/conformance/cases/*.yev | wc -l` | `327` |
| A private extension's method is refused from another module | `cargo test --test project a_private_extension_is_not_reachable_from_another_module` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out` |
| A `pub` extension's method is reachable from another module | `cargo test --test project a_pub_extension_is_reachable_from_another_module` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out` |
| A public function may not name a private type | `cargo test --test project a_public_function_may_not_name_a_private_type` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out` |
| A public function may name a public type | `cargo test --test project a_public_function_may_name_a_public_type` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out` |
