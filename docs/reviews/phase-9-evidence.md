# Phase 9: concurrency, the queue and suspension

Each row names what the specification requires, the command that checks it, and what the
command printed. Generated at tree `6662a468b452798422aebe03fb12ed179a54d631`, the tree of the commit the rows were generated at
(a push rewrites commits, and a tree sha names the same content whatever it rewrites them
to); a row is regenerated with every commit that touches a test target, because a row that
no longer reproduces is worse than no row.

| Requirement | Command | Result |
| --- | --- | --- |
| The workspace builds with no warnings | `cargo build --all-targets` | `Finished` |
| The lints are clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warning |
| The formatting is what `cargo fmt` writes | `cargo fmt --all --check` | exit 0, no output |
| Every check the repository runs passes | `bash tools/check.sh` | `All checks passed.` |
| The conformance suite holds 370 case programs | `ls tests/conformance/cases/*.yev \| wc -l` | `370` |
| A task body suspends at its `await` and the queue runs the task it waits for | `./target/debug/yev run tests/conformance/cases/a_task_awaits_another_and_the_queue_carries_on.yev` | `waiter start / other / waiter done / main` |
| `await` on a task that has already finished runs the next statement at once | `./target/debug/yev run tests/conformance/cases/await_of_a_finished_task_does_not_suspend.yev` | `other / waiter start / waiter done` |
| A task body may be a closure, and the names it captured come with it | `./target/debug/yev run tests/conformance/cases/a_task_body_may_be_a_closure.yev` | `7 / main` |
| An `await` written as a task body's last statement still waits | `./target/debug/yev run tests/conformance/cases/await_as_the_last_statement_still_waits.yev` | `waiter start / other / done` |
| The blocks a stopped task deferred run last in, first out | `./target/debug/yev run tests/conformance/cases/the_defers_of_a_stopped_task_run_last_in_first_out.yev` | `victim start / other / kill / second defer / first defer / done` |
| A cancelled task stops between its statements | `./target/debug/yev run tests/conformance/cases/a_cancelled_task_stops_between_its_statements.yev` | `victim start / other / kill / victim defer / done` |
| A task's type names its result, on a binding and on a parameter | `./target/debug/yev run tests/conformance/cases/a_task_type_names_its_result.yev` | `7` |
| A task opens and reads a file of its own | `./target/debug/yev run tests/conformance/cases/a_task_opens_its_own_file.yev` | `hello` |
| A task answers the value its body returns, and `join` answers it | `./target/debug/yev run tests/conformance/cases/a_task_answers_the_value_its_body_returns.yev` | `42` |
| A `return` in a task body ends it where it stands | `./target/debug/yev run tests/conformance/cases/a_return_ends_a_task_body.yev` | `early start / other` |
| A `return` before an `await` ends the task body, so the `await` never runs | `./target/debug/yev run tests/conformance/cases/a_return_before_an_await_ends_the_body.yev` | `start / other` |
| A child outlives the task that spawned it, which is why the first acceptance item is open | `./target/debug/yev run tests/conformance/cases/a_child_outlives_the_scope_that_spawned_it.yev` | `parent ends / child 1 / child 2 / child 3 / done` |
| `await` waits for a `Task` | `./target/debug/yev run tests/conformance/cases/await_needs_a_task.yev` | "error[YEV3135]: `await` waits for a `Task`, and `Int64` is not one" |
| `await` may be written in a task body and nowhere else | `./target/debug/yev run tests/conformance/cases/await_outside_a_task_body.yev` | "error[YEV4058]: `await` may be written in a task body and nowhere else: the program itself has no queue to wait for" |
| `await` is a statement of a task body, not a call inside a bigger statement | `./target/debug/yev run tests/conformance/cases/await_inside_a_bigger_statement.yev` | "error[YEV4061]: `await` is a statement of a task body, and this one is written inside a bigger statement: a task suspends between the statements of its body (in task 1, spawned by the program)" |
| A task suspends between the statements of its own body, so a function it called cannot `await` | `./target/debug/yev run tests/conformance/cases/await_inside_a_called_function.yev` | "error[YEV4062]: `await` is written in `helper`, which a task body called: a task suspends between the statements of its own body (in task 1, spawned by the program)" |
| Two tasks that await each other cannot finish, even when the `await` is the last statement of both | `./target/debug/yev run tests/conformance/cases/await_of_a_task_that_waits_back_is_refused.yev` | "error[YEV4060]: no task on the queue can finish: task 1 (spawned by the program), task 2 (spawned by the program) are waiting for one another, and nothing is left to run" |
| A ring of three tasks that await one another cannot finish | `./target/debug/yev run tests/conformance/cases/a_ring_of_three_tasks_that_wait_cannot_finish.yev` | "error[YEV4060]: no task on the queue can finish: task 1 (spawned by the program), task 2 (spawned by the program), task 3 (spawned by the program) are waiting for one another, and nothing is left to run" |
| A failure inside a task names the task and the task that spawned it | `./target/debug/yev run tests/conformance/cases/a_task_that_fails_names_itself_and_its_parent.yev` | "error[YEV4043]: panic: boom (in task 2, spawned by task 1)" |
| A task body cannot read a `File` the program opened | `./target/debug/yev run tests/conformance/cases/a_task_body_does_not_read_a_file_the_program_opened.yev` | "error[YEV4066]: a task body reads `handle`, which is a `File` the program opened, and a handle does not cross into a task: it stays in the scope that opened it (in task 1, spawned by the program)" |
| Joining a task cancelled before it ran is refused | `./target/debug/yev run tests/conformance/cases/join_of_a_cancelled_task_is_refused.yev` | "error[YEV4064]: `join` waits for a task that was cancelled, and a task that did not run to its end answers nothing" |
| `await` inside a `defer` block names the block it is written in | `./target/debug/yev run tests/conformance/cases/await_inside_a_defer_block.yev` | "error[YEV4063]: `await` is written in a `defer` block, which runs after the statements of a task body: a task suspends between those statements, not inside what it defers (in task 1, spawned by the program)" |
| A queue whose tasks all wait for one another cannot finish | `./target/debug/yev run tests/conformance/cases/a_queue_where_every_task_waits_cannot_finish.yev` | "error[YEV4060]: no task on the queue can finish: task 1 (spawned by the program), task 2 (spawned by the program) are waiting for one another, and nothing is left to run" |
| A project awaits a task and the queue carries on | `cargo test --test project a_project_awaits_a_task_and_the_queue_carries_on` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.00s` |
| A project reads a task's result | `cargo test --test project a_project_reads_a_tasks_result` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 64 filtered out; finished in 0.00s` |
| The reserved list matches part 06 §6.2 | `cargo test --test reserved_words the_reserved_list_matches_part_06_section_6_2` | `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s` |
