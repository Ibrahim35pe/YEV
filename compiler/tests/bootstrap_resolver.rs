//! The resolver in YEV, held to the form `docs/bootstrap/resolve.md` describes.
//!
//! The resolver's input is the token form, the same one the parser reads, and its answer is the
//! written form of what the pass found. This file holds the first section of that form - the file's
//! own scope, the scope each function's body opens, and the items a file declares - over the corpus.
//!
//! The items are compared for every case `yev resolve` answers. The scopes are compared for the cases
//! whose form has no scope inside a function: the resolver in YEV opens the file's scope and one scope
//! per function, and a case with a block, a loop or a branch of its own has a scope it does not write
//! yet. That boundary is computed from the form and the token stream rather than from the resolver's
//! output - a comparison that skipped the cases its own answer did not match would pass by matching
//! itself.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 548;

/// The cases `yev resolve` answers and this comparison covers, pinned.
const COMPARED: usize = 450;

/// The cases whose scopes this comparison covers, by name: every case the pass answers.
///
/// A count would move with the work and could not tell a wrong scope from a shape the resolver does
/// not write yet - both make the count smaller in the same direction. A name on this list means the
/// resolver wrote exactly the scopes Stage 0 wrote for that case, in order, and a case joins the list
/// only when that has been watched. A listed case that stops matching is a defect; a case that is not
/// listed is not claimed.
const SCOPED: [&str; 450] = [
    "a_block_that_returns_leaves_the_function.yev",
    "a_borrow_is_not_bound_to_a_name.yev",
    "a_borrow_of_a_borrow_is_refused.yev",
    "a_borrow_reads_a_handle_without_moving_it.yev",
    "a_break_ends_a_while_that_can_only_end_that_way.yev",
    "a_break_in_a_while_leaves_the_inner_loop_only.yev",
    "a_break_stops_a_bounded_while_at_once.yev",
    "a_call_that_may_suspend_inside_a_block_is_refused.yev",
    "a_call_that_may_suspend_is_a_statement_of_its_own.yev",
    "a_call_through_a_parenthesised_value.yev",
    "a_call_to_a_deprecated_function_is_refused.yev",
    "a_cancelled_group_leaves_no_live_member.yev",
    "a_cancelled_group_takes_a_member_and_stops_it.yev",
    "a_cancelled_task_stops_between_its_statements.yev",
    "a_channel_needs_a_capacity_of_at_least_one.yev",
    "a_channel_needs_the_type_of_its_values_written.yev",
    "a_child_that_awaits_its_parent_cannot_finish.yev",
    "a_clause_for_another_element_type_is_refused.yev",
    "a_clause_is_discharged_on_every_call_in_a_loop.yev",
    "a_clause_names_the_traits_argument.yev",
    "a_closed_channel_answers_none.yev",
    "a_closed_mailbox_ends_an_actors_loop.yev",
    "a_closure_captures_a_copy.yev",
    "a_closure_is_a_function_value.yev",
    "a_closure_that_may_suspend_called_through_a_value.yev",
    "a_collection_answers_the_iterable_protocol.yev",
    "a_collection_satisfies_an_iterable_clause.yev",
    "a_contract_that_holds_lets_the_call_run.yev",
    "a_conversion_to_a_type_that_takes_arguments.yev",
    "a_declared_type_is_walked_through_its_items.yev",
    "a_deprecated_function_that_is_never_called_runs.yev",
    "a_derived_comparison_needs_fields_it_can_compare.yev",
    "a_derived_equal_compares_every_field.yev",
    "a_derived_equal_is_a_method_of_the_type_that_asked.yev",
    "a_divisor_that_propagation_makes_zero.yev",
    "a_file_inside_a_result_does_not_cross_into_a_task.yev",
    "a_file_on_its_own_cannot_import.yev",
    "a_file_that_is_not_there_is_none.yev",
    "a_float_division_by_zero_stops.yev",
    "a_float_that_leaves_its_range_stops.yev",
    "a_generic_function_is_not_a_value.yev",
    "a_generic_function_passes_its_clause_on.yev",
    "a_generic_trait_is_implemented_for_one_element_type.yev",
    "a_group_cannot_be_compared.yev",
    "a_group_counts_its_live_members.yev",
    "a_group_is_not_a_field.yev",
    "a_group_is_not_a_parameter.yev",
    "a_group_is_not_a_return_type.yev",
    "a_group_is_not_a_type_argument.yev",
    "a_group_is_not_an_element.yev",
    "a_group_is_not_captured_by_an_anonymous_function.yev",
    "a_group_whose_members_wait_cannot_finish.yev",
    "a_guard_leaves_the_function_when_it_fails.yev",
    "a_guard_narrows_what_it_settled.yev",
    "a_guard_whose_else_falls_through_is_refused.yev",
    "a_handle_is_not_moved_into_a_for_body.yev",
    "a_handle_is_not_moved_into_a_loop_body.yev",
    "a_handle_is_not_moved_into_a_while_body.yev",
    "a_handle_moves_into_the_scope_that_binds_it.yev",
    "a_hint_does_not_change_what_a_program_does.yev",
    "a_key_written_twice_keeps_its_place.yev",
    "a_lambda_in_a_block_in_a_lambda_reads_outside_both.yev",
    "a_lambda_that_panics_reports_its_own_frame.yev",
    "a_lambda_three_bodies_deep_reads_a_name_outside_all.yev",
    "a_lambda_two_bodies_deep_reads_a_name_outside_both.yev",
    "a_lambda_written_in_a_loop_captures_that_turn.yev",
    "a_local_in_a_nested_block_shadows_a_deprecated_function.yev",
    "a_local_shadows_a_deprecated_function.yev",
    "a_loop_that_cannot_leave_still_stops_at_the_depth_limit.yev",
    "a_loop_that_cannot_leave_still_stops_on_a_division.yev",
    "a_loop_that_cannot_leave_still_stops_on_an_overflow.yev",
    "a_loop_that_never_ends_is_stopped.yev",
    "a_macro_argument_keeps_the_names_around_it.yev",
    "a_macro_call_names_a_macro_the_program_declares.yev",
    "a_macro_is_declared_once.yev",
    "a_macro_is_replaced_by_its_template.yev",
    "a_macro_may_not_carry_a_handle_or_a_wait.yev",
    "a_macro_takes_the_arguments_its_template_uses.yev",
    "a_macro_that_expands_into_itself_is_stopped.yev",
    "a_main_function_beside_statements_is_refused.yev",
    "a_main_function_nothing_calls_is_refused.yev",
    "a_map_and_a_set_are_compared_by_what_they_hold.yev",
    "a_map_is_walked_over_its_keys.yev",
    "a_map_literal_of_pairs.yev",
    "a_map_written_in_yev_runs_once_per_element.yev",
    "a_may_suspend_function_called_from_the_program_is_refused.yev",
    "a_may_suspend_function_called_through_a_binding.yev",
    "a_may_suspend_function_called_through_a_binding_from_the_program.yev",
    "a_may_suspend_function_passed_where_the_type_does_not_say_so.yev",
    "a_method_of_the_same_name_is_not_an_implementation.yev",
    "a_moved_handle_cannot_be_used.yev",
    "a_name_bound_again_after_a_move.yev",
    "a_negative_float_division_by_zero_stops.yev",
    "a_negative_float_is_the_number_it_writes.yev",
    "a_negative_position_is_refused_when_compiled.yev",
    "a_negative_sleep_is_refused.yev",
    "a_negative_timeout_is_refused.yev",
    "a_panic_reports_the_calls_that_led_to_it.yev",
    "a_panic_through_a_value_names_the_call.yev",
    "a_panicking_arm_leaves_the_function.yev",
    "a_parameter_change_declares_a_var.yev",
    "a_parameter_has_one_where_clause.yev",
    "a_parameter_shadows_a_deprecated_function.yev",
    "a_parameter_without_the_iterable_clause_is_not_walkable.yev",
    "a_parent_does_not_finish_before_the_child_it_spawned.yev",
    "a_plain_struct_before_a_derived_one.yev",
    "a_plain_struct_between_two_derived_ones.yev",
    "a_position_at_the_length_is_past_the_last_value.yev",
    "a_postcondition_is_checked_when_it_returns.yev",
    "a_precondition_is_checked_when_the_function_is_called.yev",
    "a_producer_and_a_consumer_loop_exchange_every_value.yev",
    "a_pub_declaration_is_callable_in_its_own_module.yev",
    "a_question_mark_needs_a_result.yev",
    "a_question_mark_needs_a_result_returning_function.yev",
    "a_question_mark_needs_the_same_error_type.yev",
    "a_queue_where_every_task_waits_cannot_finish.yev",
    "a_range_a_loop_was_given_does_not_change.yev",
    "a_range_is_a_value.yev",
    "a_receive_in_an_inner_loop_keeps_its_iteration.yev",
    "a_receive_inside_a_branch_is_refused.yev",
    "a_receive_inside_a_for_loop_keeps_its_iteration.yev",
    "a_receive_inside_a_while_loop_keeps_its_iteration.yev",
    "a_receive_on_an_empty_channel_waits_for_a_sender.yev",
    "a_recursion_at_the_depth_the_language_allows_answers.yev",
    "a_recursive_panic_names_every_frame_it_passed.yev",
    "a_relative_path_is_written_in_the_directory_the_run_was_given.yev",
    "a_remainder_at_the_edge_of_the_range.yev",
    "a_resource_has_no_equality.yev",
    "a_resource_is_not_assigned_from_a_loop_body.yev",
    "a_resource_is_not_assigned_to_an_outer_name.yev",
    "a_resource_is_not_printed.yev",
    "a_resource_is_not_stored_in_a_container.yev",
    "a_resource_is_reassigned_in_its_own_scope.yev",
    "a_resource_stays_in_the_scope_that_opened_it.yev",
    "a_result_is_propagated_with_the_question_mark.yev",
    "a_return_before_an_await_ends_the_body.yev",
    "a_return_ends_a_task_body.yev",
    "a_ring_of_three_tasks_that_wait_cannot_finish.yev",
    "a_scope_releases_the_file_it_opened.yev",
    "a_sealed_trait_may_be_implemented_where_it_is_declared.yev",
    "a_send_inside_a_loop_that_has_to_wait_keeps_its_iteration.yev",
    "a_send_on_a_full_channel_waits_for_a_receiver.yev",
    "a_send_through_a_stream_is_refused.yev",
    "a_shadowing_binding_does_not_revive_a_moved_name.yev",
    "a_sleep_in_a_defer_block_is_refused.yev",
    "a_sleep_inside_a_branch_is_refused.yev",
    "a_sleep_inside_a_loop_keeps_its_iteration.yev",
    "a_sleeping_task_is_not_waiting_for_a_task.yev",
    "a_spawned_task_runs_before_the_run_ends.yev",
    "a_statement_after_a_match_that_ends_never_runs.yev",
    "a_statement_after_a_return_never_runs.yev",
    "a_stopped_operation_stops_the_tasks_its_task_started.yev",
    "a_stopped_operation_writes_nothing_after_the_deadline.yev",
    "a_stream_answers_none_after_the_channel_is_closed.yev",
    "a_stream_carries_the_type_its_channel_carries.yev",
    "a_stream_carries_the_values_a_sender_sends.yev",
    "a_stream_needs_the_type_of_its_values_written.yev",
    "a_subsequence_of_structs_copies_every_slot.yev",
    "a_sum_that_propagation_makes_overflow.yev",
    "a_task_an_operation_left_behind_is_stopped_with_it.yev",
    "a_task_answers_the_value_its_body_returns.yev",
    "a_task_awaits_another_and_the_queue_carries_on.yev",
    "a_task_body_does_not_answer_a_file.yev",
    "a_task_body_does_not_read_a_file_the_program_opened.yev",
    "a_task_body_does_not_read_the_programs_group.yev",
    "a_task_body_may_be_a_closure.yev",
    "a_task_opens_its_own_file.yev",
    "a_task_spawned_by_an_actor_reads_a_copy_of_its_state.yev",
    "a_task_that_fails_names_itself_and_its_parent.yev",
    "a_task_that_sleeps_lets_the_queue_run.yev",
    "a_task_type_does_not_hold_a_file.yev",
    "a_task_type_names_its_result.yev",
    "a_task_waiting_on_a_channel_that_nobody_sends_to_cannot_finish.yev",
    "a_template_forwards_an_expression_that_contains_its_parameter.yev",
    "a_template_forwards_its_parameter_to_another_macro.yev",
    "a_template_forwards_three_levels_deep.yev",
    "a_timed_out_operation_is_stopped_rather_than_left_waiting.yev",
    "a_trait_implemented_for_text.yev",
    "a_trait_with_two_type_parameters.yev",
    "a_type_carries_one_derive_for_each_comparison.yev",
    "a_type_is_reflected_once.yev",
    "a_type_parameter_cannot_be_a_type_the_language_has.yev",
    "a_type_parameter_is_declared_once.yev",
    "a_type_parameter_without_a_clause_has_no_method.yev",
    "a_type_that_asks_for_its_description_runs.yev",
    "a_use_of_the_deprecated_name_beside_a_shadowing_one_is_refused.yev",
    "a_wait_inside_a_for_advances_the_iteration.yev",
    "a_wait_inside_a_loop_inside_an_if_is_refused.yev",
    "a_wait_inside_a_nested_loop_resumes.yev",
    "a_wait_inside_a_while_in_a_task_body_resumes.yev",
    "a_where_clause_does_not_grant_arithmetic.yev",
    "a_where_clause_grants_the_trait_method.yev",
    "a_where_clause_names_a_trait.yev",
    "a_where_clause_no_type_satisfies_is_refused.yev",
    "a_where_clause_on_an_undeclared_parameter_is_refused.yev",
    "a_zero_over_zero_stops.yev",
    "add_text_and_number.yev",
    "ambiguous_case.yev",
    "an_actor_reads_its_mailbox_through_a_stream.yev",
    "an_actor_that_nobody_closes_cannot_finish.yev",
    "an_anonymous_function_changes_its_own_names.yev",
    "an_anonymous_function_that_waits_is_a_task_body.yev",
    "an_assertion_stops_the_run.yev",
    "an_assertion_that_holds_does_nothing.yev",
    "an_async_call_in_a_function_that_cannot_suspend_is_refused.yev",
    "an_async_function_suspends_where_it_awaits.yev",
    "an_attribute_the_language_does_not_have_is_refused.yev",
    "an_empty_bracket_is_a_map_of_no_entries.yev",
    "an_empty_option_of_a_handle_holds_no_handle.yev",
    "an_exclusive_borrow_beside_a_shared_one_of_another_handle.yev",
    "an_exclusive_borrow_is_not_taken_beside_another.yev",
    "an_exclusive_borrow_writes_through_the_handle.yev",
    "an_extension_on_a_builtin_alias_is_the_builtin_type.yev",
    "an_implementation_writes_self_for_the_type_it_implements.yev",
    "an_implementation_written_after_the_call_site_counts.yev",
    "an_index_that_propagation_puts_past_the_end.yev",
    "an_operation_that_joins_two_children_answers_their_sum.yev",
    "an_operation_that_spawns_and_joins_answers_its_result.yev",
    "an_operation_whose_child_finishes_in_time_answers_its_result.yev",
    "an_operation_whose_child_finishes_in_time_keeps_what_it_wrote.yev",
    "an_operation_whose_child_outlasts_the_deadline_answers_none.yev",
    "an_optional_of_a_function_type.yev",
    "an_overflowing_division_stops.yev",
    "an_overload_set_is_told_apart_by_arity.yev",
    "an_overloaded_name_is_not_a_value.yev",
    "arabic_identifiers.yev",
    "array_length_mismatch.yev",
    "array_literal_and_len.yev",
    "array_needs_a_length.yev",
    "array_position_out_of_range.yev",
    "await_as_the_last_statement_still_waits.yev",
    "await_inside_a_bigger_statement.yev",
    "await_inside_a_called_function.yev",
    "await_inside_a_defer_block.yev",
    "await_needs_a_task.yev",
    "await_of_a_finished_task_does_not_suspend.yev",
    "await_of_a_task_that_waits_back_is_refused.yev",
    "await_outside_a_task_body.yev",
    "booleans.yev",
    "break_and_continue_are_at_home_in_a_while.yev",
    "call_a_field_that_is_not_a_function.yev",
    "call_a_value_that_is_not_a_function.yev",
    "call_through_a_field.yev",
    "call_through_a_position.yev",
    "call_through_a_value_arity_mismatch.yev",
    "cancel_needs_a_task.yev",
    "cancel_stops_a_task_that_has_not_started.yev",
    "case_sensitive.yev",
    "comments.yev",
    "const_binding.yev",
    "construction_as_argument.yev",
    "construction_as_return.yev",
    "construction_in_a_list.yev",
    "construction_in_assignment.yev",
    "construction_in_equality.yev",
    "construction_type_mismatch.yev",
    "convert_a_fraction_fallible.yev",
    "convert_a_fraction_out_of_range.yev",
    "convert_a_fraction_truncates.yev",
    "convert_a_negative_fraction_below_the_range_stops.yev",
    "convert_a_negative_value_computed_at_run_time_stops.yev",
    "convert_a_value_at_run_time_truncates.yev",
    "convert_a_whole_number.yev",
    "convert_a_whole_number_at_run_time_widens.yev",
    "convert_a_whole_number_fallible.yev",
    "convert_text.yev",
    "convert_the_top_of_int64_is_out_of_range.yev",
    "convert_to_a_float_out_of_range.yev",
    "decimal_not_implemented.yev",
    "defer_at_the_top_of_a_program_runs.yev",
    "defer_runs_when_the_scope_exits.yev",
    "deprecated_is_written_once_on_a_declaration.yev",
    "deprecated_needs_the_message_it_carries.yev",
    "derive_names_the_comparison_it_generates.yev",
    "destructuring_a_case_field.yev",
    "division_by_zero.yev",
    "doc_comments.yev",
    "enum_and_match.yev",
    "enum_case_without_fields.yev",
    "equality_across_types.yev",
    "err_of_a_file_is_refused.yev",
    "escapes.yev",
    "exponent_forms.yev",
    "fallback_needs_optional.yev",
    "field_less_case_annotation.yev",
    "field_of_a_case.yev",
    "field_of_a_number.yev",
    "field_wins_over_a_method_of_the_same_name.yev",
    "float32_precision.yev",
    "float_arithmetic_and_comparisons.yev",
    "float_cannot_be_a_key.yev",
    "float_forms.yev",
    "for_over_a_number.yev",
    "for_over_list.yev",
    "for_over_range.yev",
    "function_argument_mismatch.yev",
    "function_arity_mismatch.yev",
    "function_cannot_be_a_key.yev",
    "function_cannot_be_compared.yev",
    "function_ending_in_loop.yev",
    "function_type_mismatch.yev",
    "function_types.yev",
    "function_values.yev",
    "generic_arguments_disagree.yev",
    "generic_body_is_rigid.yev",
    "generic_first.yev",
    "generic_identity.yev",
    "generic_parameter_in_no_parameter.yev",
    "get_needs_a_map.yev",
    "group_live_needs_a_group.yev",
    "has_needs_a_container.yev",
    "index_of_a_number.yev",
    "inherent_method_wins_over_a_trait_method.yev",
    "int128_below_int64.yev",
    "int128_maximum.yev",
    "int16_negation_overflow.yev",
    "int32_negation_overflow.yev",
    "int64_minimum.yev",
    "int64_negation_overflow.yev",
    "int8_negation_overflow.yev",
    "int8_overflow.yev",
    "integer_bounds.yev",
    "integer_too_large.yev",
    "join_of_a_cancelled_task_is_refused.yev",
    "join_waits_for_a_task.yev",
    "legitimate_constructions.yev",
    "len_of_a_number.yev",
    "list_cannot_be_a_key.yev",
    "list_index.yev",
    "list_is_a_value.yev",
    "list_literal.yev",
    "list_position_out_of_range.yev",
    "list_type_mismatch.yev",
    "literal_either_side.yev",
    "literal_suffixes.yev",
    "loop_break_continue.yev",
    "map_key_types.yev",
    "map_literal_and_lookup.yev",
    "match_binding_and_wildcard.yev",
    "match_duplicate_pattern.yev",
    "match_guard.yev",
    "match_last_arm_guarded.yev",
    "match_not_exhaustive.yev",
    "match_on_a_number.yev",
    "match_pattern_arity.yev",
    "match_unknown_case.yev",
    "match_unreachable_arm.yev",
    "method_argument_mismatch.yev",
    "method_arity_mismatch.yev",
    "method_call.yev",
    "method_on_a_value_that_has_no_method.yev",
    "missing_return.yev",
    "multiline_text.yev",
    "negate_unsigned.yev",
    "negative_bounds.yev",
    "next_needs_a_stream.yev",
    "none_needs_a_type.yev",
    "null_and_equality.yev",
    "number_bases.yev",
    "number_ordering.yev",
    "numeric_conversion.yev",
    "ok_of_a_file_is_refused.yev",
    "only_a_resource_is_borrowed.yev",
    "option_type_arguments.yev",
    "optional_fallback.yev",
    "optional_narrowing.yev",
    "optional_type_syntax.yev",
    "precedence.yev",
    "print_a_tuple.yev",
    "print_an_optional.yev",
    "print_needs_a_printable_type.yev",
    "print_text.yev",
    "push_answers_a_new_list.yev",
    "push_needs_a_list.yev",
    "pushing_a_struct_keeps_every_slot.yev",
    "range_is_lazy.yev",
    "record_declaration.yev",
    "recursion_before_declaration.yev",
    "reflect_carries_nothing_between_its_parentheses.yev",
    "reflect_is_written_on_a_type.yev",
    "remainder_on_floats.yev",
    "reserved_word_neighbours.yev",
    "result_construction.yev",
    "runaway_recursion.yev",
    "send_needs_a_channel.yev",
    "sending_on_a_closed_channel_is_refused.yev",
    "set_literal_and_membership.yev",
    "set_of_floats.yev",
    "sleep_in_a_called_function_suspends_that_frame.yev",
    "some_of_a_file_is_refused.yev",
    "spawn_in_needs_a_function_that_takes_nothing.yev",
    "spawn_needs_a_function_that_takes_nothing.yev",
    "spawn_puts_a_task_on_the_queue_and_join_drains_it.yev",
    "stream_needs_a_channel.yev",
    "string_ordering.yev",
    "struct_declaration_and_fields.yev",
    "struct_field_given_twice.yev",
    "struct_holding_a_function_cannot_be_compared.yev",
    "struct_missing_field.yev",
    "struct_unknown_field.yev",
    "struct_wrong_value_count.yev",
    "structural_equality.yev",
    "subsequence_backwards_range.yev",
    "subsequence_copies_a_range.yev",
    "subsequence_of_a_non_sequence.yev",
    "subsequence_out_of_range.yev",
    "text_byte_needs_a_string.yev",
    "text_byte_past_the_end.yev",
    "text_byte_reads_one_byte.yev",
    "text_equality_after_a_choice.yev",
    "text_equality_reads_every_byte.yev",
    "text_equality_through_a_parameter.yev",
    "text_is_not_a_number.yev",
    "text_keeps_whitespace.yev",
    "text_length_counts_bytes.yev",
    "text_length_of_a_number.yev",
    "text_slice_inside_a_character.yev",
    "text_slice_is_a_range_of_bytes.yev",
    "text_slice_needs_a_string.yev",
    "text_slice_past_the_end.yev",
    "text_slice_that_ends_before_it_starts.yev",
    "the_body_between_reads_nothing_the_inner_one_reads.yev",
    "the_defers_of_a_stopped_task_run_last_in_first_out.yev",
    "the_name_of_a_deprecated_function_may_not_be_bound.yev",
    "the_name_of_a_deprecated_function_may_not_be_passed.yev",
    "trait_method_call.yev",
    "tuple_literal_and_elements.yev",
    "tuple_position_out_of_range.yev",
    "tuple_type_mismatch.yev",
    "two_parameters_with_two_clauses.yev",
    "two_positions_in_a_row.yev",
    "two_senders_change_an_actors_state_once_per_message.yev",
    "two_shared_borrows_are_allowed.yev",
    "two_tasks_exchange_a_value_through_a_channel.yev",
    "two_templates_forward_to_each_other_and_terminate.yev",
    "two_types_through_one_generic_function.yev",
    "type_mismatch.yev",
    "type_parameter_has_no_equality_yet.yev",
    "typed_declarations.yev",
    "uint128_above_int64.yev",
    "unknown_type.yev",
    "var_reassignment.yev",
    "vector_is_a_list.yev",
    "whitespace_free.yev",
    "wide_integer_suffix.yev",
    "with_timeout_answers_none_when_the_operation_is_too_slow.yev",
    "with_timeout_answers_the_result_of_an_operation_that_finishes_in_time.yev",
    "with_timeout_inside_a_branch_is_refused.yev",
    "with_timeout_needs_a_function.yev",
    "with_timeout_needs_a_function_that_takes_nothing.yev",
];

/// The reads the resolver writes over the cases on that list, pinned.
const READS: usize = 3464;

/// The `item` lines the resolver writes over those cases, pinned.
const ITEMS: usize = 339;

/// The cases whose reads are compared, by name: the ones where the resolver writes the same reads, in
/// the same order, as the form. A case joins when that has been watched, and a case that is not on the
/// list is not claimed.
const USED: [&str; 446] = [
    "a_block_that_returns_leaves_the_function.yev",
    "a_borrow_is_not_bound_to_a_name.yev",
    "a_borrow_of_a_borrow_is_refused.yev",
    "a_borrow_reads_a_handle_without_moving_it.yev",
    "a_break_ends_a_while_that_can_only_end_that_way.yev",
    "a_break_in_a_while_leaves_the_inner_loop_only.yev",
    "a_break_stops_a_bounded_while_at_once.yev",
    "a_call_that_may_suspend_inside_a_block_is_refused.yev",
    "a_call_that_may_suspend_is_a_statement_of_its_own.yev",
    "a_call_through_a_parenthesised_value.yev",
    "a_call_to_a_deprecated_function_is_refused.yev",
    "a_cancelled_group_leaves_no_live_member.yev",
    "a_cancelled_group_takes_a_member_and_stops_it.yev",
    "a_cancelled_task_stops_between_its_statements.yev",
    "a_channel_needs_a_capacity_of_at_least_one.yev",
    "a_channel_needs_the_type_of_its_values_written.yev",
    "a_child_that_awaits_its_parent_cannot_finish.yev",
    "a_clause_for_another_element_type_is_refused.yev",
    "a_clause_is_discharged_on_every_call_in_a_loop.yev",
    "a_clause_names_the_traits_argument.yev",
    "a_closed_channel_answers_none.yev",
    "a_closed_mailbox_ends_an_actors_loop.yev",
    "a_closure_captures_a_copy.yev",
    "a_closure_is_a_function_value.yev",
    "a_closure_that_may_suspend_called_through_a_value.yev",
    "a_collection_answers_the_iterable_protocol.yev",
    "a_collection_satisfies_an_iterable_clause.yev",
    "a_contract_that_holds_lets_the_call_run.yev",
    "a_conversion_to_a_type_that_takes_arguments.yev",
    "a_declared_type_is_walked_through_its_items.yev",
    "a_deprecated_function_that_is_never_called_runs.yev",
    "a_derived_comparison_needs_fields_it_can_compare.yev",
    "a_derived_equal_compares_every_field.yev",
    "a_derived_equal_is_a_method_of_the_type_that_asked.yev",
    "a_divisor_that_propagation_makes_zero.yev",
    "a_file_inside_a_result_does_not_cross_into_a_task.yev",
    "a_file_on_its_own_cannot_import.yev",
    "a_file_that_is_not_there_is_none.yev",
    "a_float_division_by_zero_stops.yev",
    "a_float_that_leaves_its_range_stops.yev",
    "a_generic_function_is_not_a_value.yev",
    "a_generic_function_passes_its_clause_on.yev",
    "a_generic_trait_is_implemented_for_one_element_type.yev",
    "a_group_cannot_be_compared.yev",
    "a_group_counts_its_live_members.yev",
    "a_group_is_not_a_field.yev",
    "a_group_is_not_a_parameter.yev",
    "a_group_is_not_a_return_type.yev",
    "a_group_is_not_a_type_argument.yev",
    "a_group_is_not_an_element.yev",
    "a_group_is_not_captured_by_an_anonymous_function.yev",
    "a_group_whose_members_wait_cannot_finish.yev",
    "a_guard_leaves_the_function_when_it_fails.yev",
    "a_guard_narrows_what_it_settled.yev",
    "a_guard_whose_else_falls_through_is_refused.yev",
    "a_handle_is_not_moved_into_a_for_body.yev",
    "a_handle_is_not_moved_into_a_loop_body.yev",
    "a_handle_is_not_moved_into_a_while_body.yev",
    "a_handle_moves_into_the_scope_that_binds_it.yev",
    "a_hint_does_not_change_what_a_program_does.yev",
    "a_key_written_twice_keeps_its_place.yev",
    "a_lambda_in_a_block_in_a_lambda_reads_outside_both.yev",
    "a_lambda_that_panics_reports_its_own_frame.yev",
    "a_lambda_three_bodies_deep_reads_a_name_outside_all.yev",
    "a_lambda_two_bodies_deep_reads_a_name_outside_both.yev",
    "a_lambda_written_in_a_loop_captures_that_turn.yev",
    "a_local_in_a_nested_block_shadows_a_deprecated_function.yev",
    "a_local_shadows_a_deprecated_function.yev",
    "a_loop_that_cannot_leave_still_stops_at_the_depth_limit.yev",
    "a_loop_that_cannot_leave_still_stops_on_a_division.yev",
    "a_loop_that_cannot_leave_still_stops_on_an_overflow.yev",
    "a_loop_that_never_ends_is_stopped.yev",
    "a_macro_argument_keeps_the_names_around_it.yev",
    "a_macro_call_names_a_macro_the_program_declares.yev",
    "a_macro_is_declared_once.yev",
    "a_macro_is_replaced_by_its_template.yev",
    "a_macro_may_not_carry_a_handle_or_a_wait.yev",
    "a_macro_takes_the_arguments_its_template_uses.yev",
    "a_macro_that_expands_into_itself_is_stopped.yev",
    "a_main_function_beside_statements_is_refused.yev",
    "a_main_function_nothing_calls_is_refused.yev",
    "a_map_and_a_set_are_compared_by_what_they_hold.yev",
    "a_map_is_walked_over_its_keys.yev",
    "a_map_literal_of_pairs.yev",
    "a_map_written_in_yev_runs_once_per_element.yev",
    "a_may_suspend_function_called_from_the_program_is_refused.yev",
    "a_may_suspend_function_called_through_a_binding.yev",
    "a_may_suspend_function_called_through_a_binding_from_the_program.yev",
    "a_may_suspend_function_passed_where_the_type_does_not_say_so.yev",
    "a_method_of_the_same_name_is_not_an_implementation.yev",
    "a_moved_handle_cannot_be_used.yev",
    "a_name_bound_again_after_a_move.yev",
    "a_negative_float_division_by_zero_stops.yev",
    "a_negative_float_is_the_number_it_writes.yev",
    "a_negative_position_is_refused_when_compiled.yev",
    "a_negative_sleep_is_refused.yev",
    "a_negative_timeout_is_refused.yev",
    "a_panic_reports_the_calls_that_led_to_it.yev",
    "a_panic_through_a_value_names_the_call.yev",
    "a_panicking_arm_leaves_the_function.yev",
    "a_parameter_change_declares_a_var.yev",
    "a_parameter_has_one_where_clause.yev",
    "a_parameter_shadows_a_deprecated_function.yev",
    "a_parameter_without_the_iterable_clause_is_not_walkable.yev",
    "a_parent_does_not_finish_before_the_child_it_spawned.yev",
    "a_plain_struct_before_a_derived_one.yev",
    "a_plain_struct_between_two_derived_ones.yev",
    "a_position_at_the_length_is_past_the_last_value.yev",
    "a_postcondition_is_checked_when_it_returns.yev",
    "a_precondition_is_checked_when_the_function_is_called.yev",
    "a_producer_and_a_consumer_loop_exchange_every_value.yev",
    "a_pub_declaration_is_callable_in_its_own_module.yev",
    "a_question_mark_needs_a_result.yev",
    "a_question_mark_needs_a_result_returning_function.yev",
    "a_question_mark_needs_the_same_error_type.yev",
    "a_queue_where_every_task_waits_cannot_finish.yev",
    "a_range_a_loop_was_given_does_not_change.yev",
    "a_range_is_a_value.yev",
    "a_receive_in_an_inner_loop_keeps_its_iteration.yev",
    "a_receive_inside_a_branch_is_refused.yev",
    "a_receive_inside_a_for_loop_keeps_its_iteration.yev",
    "a_receive_inside_a_while_loop_keeps_its_iteration.yev",
    "a_receive_on_an_empty_channel_waits_for_a_sender.yev",
    "a_recursion_at_the_depth_the_language_allows_answers.yev",
    "a_recursive_panic_names_every_frame_it_passed.yev",
    "a_relative_path_is_written_in_the_directory_the_run_was_given.yev",
    "a_remainder_at_the_edge_of_the_range.yev",
    "a_resource_has_no_equality.yev",
    "a_resource_is_not_assigned_from_a_loop_body.yev",
    "a_resource_is_not_assigned_to_an_outer_name.yev",
    "a_resource_is_not_printed.yev",
    "a_resource_is_not_stored_in_a_container.yev",
    "a_resource_is_reassigned_in_its_own_scope.yev",
    "a_resource_stays_in_the_scope_that_opened_it.yev",
    "a_result_is_propagated_with_the_question_mark.yev",
    "a_return_before_an_await_ends_the_body.yev",
    "a_return_ends_a_task_body.yev",
    "a_ring_of_three_tasks_that_wait_cannot_finish.yev",
    "a_scope_releases_the_file_it_opened.yev",
    "a_sealed_trait_may_be_implemented_where_it_is_declared.yev",
    "a_send_inside_a_loop_that_has_to_wait_keeps_its_iteration.yev",
    "a_send_on_a_full_channel_waits_for_a_receiver.yev",
    "a_send_through_a_stream_is_refused.yev",
    "a_shadowing_binding_does_not_revive_a_moved_name.yev",
    "a_sleep_in_a_defer_block_is_refused.yev",
    "a_sleep_inside_a_branch_is_refused.yev",
    "a_sleep_inside_a_loop_keeps_its_iteration.yev",
    "a_sleeping_task_is_not_waiting_for_a_task.yev",
    "a_spawned_task_runs_before_the_run_ends.yev",
    "a_statement_after_a_match_that_ends_never_runs.yev",
    "a_statement_after_a_return_never_runs.yev",
    "a_stopped_operation_stops_the_tasks_its_task_started.yev",
    "a_stopped_operation_writes_nothing_after_the_deadline.yev",
    "a_stream_answers_none_after_the_channel_is_closed.yev",
    "a_stream_carries_the_type_its_channel_carries.yev",
    "a_stream_carries_the_values_a_sender_sends.yev",
    "a_stream_needs_the_type_of_its_values_written.yev",
    "a_subsequence_of_structs_copies_every_slot.yev",
    "a_sum_that_propagation_makes_overflow.yev",
    "a_task_an_operation_left_behind_is_stopped_with_it.yev",
    "a_task_answers_the_value_its_body_returns.yev",
    "a_task_awaits_another_and_the_queue_carries_on.yev",
    "a_task_body_does_not_answer_a_file.yev",
    "a_task_body_does_not_read_a_file_the_program_opened.yev",
    "a_task_body_does_not_read_the_programs_group.yev",
    "a_task_body_may_be_a_closure.yev",
    "a_task_opens_its_own_file.yev",
    "a_task_spawned_by_an_actor_reads_a_copy_of_its_state.yev",
    "a_task_that_fails_names_itself_and_its_parent.yev",
    "a_task_that_sleeps_lets_the_queue_run.yev",
    "a_task_type_does_not_hold_a_file.yev",
    "a_task_type_names_its_result.yev",
    "a_task_waiting_on_a_channel_that_nobody_sends_to_cannot_finish.yev",
    "a_template_forwards_an_expression_that_contains_its_parameter.yev",
    "a_template_forwards_its_parameter_to_another_macro.yev",
    "a_template_forwards_three_levels_deep.yev",
    "a_timed_out_operation_is_stopped_rather_than_left_waiting.yev",
    "a_trait_implemented_for_text.yev",
    "a_trait_with_two_type_parameters.yev",
    "a_type_carries_one_derive_for_each_comparison.yev",
    "a_type_is_reflected_once.yev",
    "a_type_parameter_cannot_be_a_type_the_language_has.yev",
    "a_type_parameter_is_declared_once.yev",
    "a_type_parameter_without_a_clause_has_no_method.yev",
    "a_type_that_asks_for_its_description_runs.yev",
    "a_use_of_the_deprecated_name_beside_a_shadowing_one_is_refused.yev",
    "a_wait_inside_a_for_advances_the_iteration.yev",
    "a_wait_inside_a_loop_inside_an_if_is_refused.yev",
    "a_wait_inside_a_nested_loop_resumes.yev",
    "a_wait_inside_a_while_in_a_task_body_resumes.yev",
    "a_where_clause_does_not_grant_arithmetic.yev",
    "a_where_clause_grants_the_trait_method.yev",
    "a_where_clause_names_a_trait.yev",
    "a_where_clause_no_type_satisfies_is_refused.yev",
    "a_where_clause_on_an_undeclared_parameter_is_refused.yev",
    "a_zero_over_zero_stops.yev",
    "add_text_and_number.yev",
    "ambiguous_case.yev",
    "an_actor_reads_its_mailbox_through_a_stream.yev",
    "an_actor_that_nobody_closes_cannot_finish.yev",
    "an_anonymous_function_changes_its_own_names.yev",
    "an_anonymous_function_that_waits_is_a_task_body.yev",
    "an_assertion_stops_the_run.yev",
    "an_assertion_that_holds_does_nothing.yev",
    "an_async_call_in_a_function_that_cannot_suspend_is_refused.yev",
    "an_async_function_suspends_where_it_awaits.yev",
    "an_attribute_the_language_does_not_have_is_refused.yev",
    "an_empty_bracket_is_a_map_of_no_entries.yev",
    "an_empty_option_of_a_handle_holds_no_handle.yev",
    "an_exclusive_borrow_beside_a_shared_one_of_another_handle.yev",
    "an_exclusive_borrow_is_not_taken_beside_another.yev",
    "an_exclusive_borrow_writes_through_the_handle.yev",
    "an_extension_on_a_builtin_alias_is_the_builtin_type.yev",
    "an_implementation_writes_self_for_the_type_it_implements.yev",
    "an_implementation_written_after_the_call_site_counts.yev",
    "an_index_that_propagation_puts_past_the_end.yev",
    "an_operation_that_joins_two_children_answers_their_sum.yev",
    "an_operation_that_spawns_and_joins_answers_its_result.yev",
    "an_operation_whose_child_finishes_in_time_answers_its_result.yev",
    "an_operation_whose_child_finishes_in_time_keeps_what_it_wrote.yev",
    "an_operation_whose_child_outlasts_the_deadline_answers_none.yev",
    "an_optional_of_a_function_type.yev",
    "an_overflowing_division_stops.yev",
    "an_overload_set_is_told_apart_by_arity.yev",
    "an_overloaded_name_is_not_a_value.yev",
    "arabic_identifiers.yev",
    "array_length_mismatch.yev",
    "array_literal_and_len.yev",
    "array_needs_a_length.yev",
    "array_position_out_of_range.yev",
    "await_as_the_last_statement_still_waits.yev",
    "await_inside_a_bigger_statement.yev",
    "await_inside_a_called_function.yev",
    "await_inside_a_defer_block.yev",
    "await_needs_a_task.yev",
    "await_of_a_finished_task_does_not_suspend.yev",
    "await_of_a_task_that_waits_back_is_refused.yev",
    "await_outside_a_task_body.yev",
    "booleans.yev",
    "break_and_continue_are_at_home_in_a_while.yev",
    "call_a_field_that_is_not_a_function.yev",
    "call_a_value_that_is_not_a_function.yev",
    "call_through_a_field.yev",
    "call_through_a_position.yev",
    "call_through_a_value_arity_mismatch.yev",
    "cancel_needs_a_task.yev",
    "cancel_stops_a_task_that_has_not_started.yev",
    "case_sensitive.yev",
    "comments.yev",
    "const_binding.yev",
    "construction_as_argument.yev",
    "construction_as_return.yev",
    "construction_in_a_list.yev",
    "construction_in_assignment.yev",
    "construction_in_equality.yev",
    "construction_type_mismatch.yev",
    "convert_a_fraction_fallible.yev",
    "convert_a_fraction_out_of_range.yev",
    "convert_a_fraction_truncates.yev",
    "convert_a_negative_fraction_below_the_range_stops.yev",
    "convert_a_negative_value_computed_at_run_time_stops.yev",
    "convert_a_value_at_run_time_truncates.yev",
    "convert_a_whole_number.yev",
    "convert_a_whole_number_at_run_time_widens.yev",
    "convert_a_whole_number_fallible.yev",
    "convert_text.yev",
    "convert_the_top_of_int64_is_out_of_range.yev",
    "convert_to_a_float_out_of_range.yev",
    "decimal_not_implemented.yev",
    "defer_at_the_top_of_a_program_runs.yev",
    "defer_runs_when_the_scope_exits.yev",
    "deprecated_is_written_once_on_a_declaration.yev",
    "deprecated_needs_the_message_it_carries.yev",
    "derive_names_the_comparison_it_generates.yev",
    "destructuring_a_case_field.yev",
    "division_by_zero.yev",
    "doc_comments.yev",
    "enum_and_match.yev",
    "enum_case_without_fields.yev",
    "equality_across_types.yev",
    "err_of_a_file_is_refused.yev",
    "escapes.yev",
    "exponent_forms.yev",
    "fallback_needs_optional.yev",
    "field_less_case_annotation.yev",
    "field_of_a_case.yev",
    "field_of_a_number.yev",
    "field_wins_over_a_method_of_the_same_name.yev",
    "float32_precision.yev",
    "float_arithmetic_and_comparisons.yev",
    "float_cannot_be_a_key.yev",
    "float_forms.yev",
    "for_over_a_number.yev",
    "for_over_list.yev",
    "for_over_range.yev",
    "function_argument_mismatch.yev",
    "function_arity_mismatch.yev",
    "function_cannot_be_compared.yev",
    "function_ending_in_loop.yev",
    "function_type_mismatch.yev",
    "function_types.yev",
    "function_values.yev",
    "generic_arguments_disagree.yev",
    "generic_body_is_rigid.yev",
    "generic_first.yev",
    "generic_identity.yev",
    "generic_parameter_in_no_parameter.yev",
    "get_needs_a_map.yev",
    "group_live_needs_a_group.yev",
    "has_needs_a_container.yev",
    "index_of_a_number.yev",
    "inherent_method_wins_over_a_trait_method.yev",
    "int128_below_int64.yev",
    "int128_maximum.yev",
    "int16_negation_overflow.yev",
    "int32_negation_overflow.yev",
    "int64_minimum.yev",
    "int64_negation_overflow.yev",
    "int8_negation_overflow.yev",
    "int8_overflow.yev",
    "integer_bounds.yev",
    "integer_too_large.yev",
    "join_of_a_cancelled_task_is_refused.yev",
    "join_waits_for_a_task.yev",
    "legitimate_constructions.yev",
    "len_of_a_number.yev",
    "list_cannot_be_a_key.yev",
    "list_index.yev",
    "list_is_a_value.yev",
    "list_literal.yev",
    "list_position_out_of_range.yev",
    "list_type_mismatch.yev",
    "literal_either_side.yev",
    "literal_suffixes.yev",
    "loop_break_continue.yev",
    "map_key_types.yev",
    "map_literal_and_lookup.yev",
    "match_binding_and_wildcard.yev",
    "match_not_exhaustive.yev",
    "match_on_a_number.yev",
    "match_pattern_arity.yev",
    "match_unknown_case.yev",
    "match_unreachable_arm.yev",
    "method_argument_mismatch.yev",
    "method_arity_mismatch.yev",
    "method_call.yev",
    "method_on_a_value_that_has_no_method.yev",
    "missing_return.yev",
    "multiline_text.yev",
    "negate_unsigned.yev",
    "negative_bounds.yev",
    "next_needs_a_stream.yev",
    "none_needs_a_type.yev",
    "null_and_equality.yev",
    "number_bases.yev",
    "number_ordering.yev",
    "numeric_conversion.yev",
    "ok_of_a_file_is_refused.yev",
    "only_a_resource_is_borrowed.yev",
    "option_type_arguments.yev",
    "optional_fallback.yev",
    "optional_narrowing.yev",
    "optional_type_syntax.yev",
    "precedence.yev",
    "print_a_tuple.yev",
    "print_an_optional.yev",
    "print_needs_a_printable_type.yev",
    "print_text.yev",
    "push_answers_a_new_list.yev",
    "push_needs_a_list.yev",
    "pushing_a_struct_keeps_every_slot.yev",
    "range_is_lazy.yev",
    "record_declaration.yev",
    "recursion_before_declaration.yev",
    "reflect_carries_nothing_between_its_parentheses.yev",
    "reflect_is_written_on_a_type.yev",
    "remainder_on_floats.yev",
    "reserved_word_neighbours.yev",
    "result_construction.yev",
    "runaway_recursion.yev",
    "send_needs_a_channel.yev",
    "sending_on_a_closed_channel_is_refused.yev",
    "set_literal_and_membership.yev",
    "set_of_floats.yev",
    "sleep_in_a_called_function_suspends_that_frame.yev",
    "some_of_a_file_is_refused.yev",
    "spawn_in_needs_a_function_that_takes_nothing.yev",
    "spawn_needs_a_function_that_takes_nothing.yev",
    "spawn_puts_a_task_on_the_queue_and_join_drains_it.yev",
    "stream_needs_a_channel.yev",
    "string_ordering.yev",
    "struct_declaration_and_fields.yev",
    "struct_field_given_twice.yev",
    "struct_holding_a_function_cannot_be_compared.yev",
    "struct_missing_field.yev",
    "struct_unknown_field.yev",
    "struct_wrong_value_count.yev",
    "structural_equality.yev",
    "subsequence_backwards_range.yev",
    "subsequence_copies_a_range.yev",
    "subsequence_of_a_non_sequence.yev",
    "subsequence_out_of_range.yev",
    "text_byte_needs_a_string.yev",
    "text_byte_past_the_end.yev",
    "text_byte_reads_one_byte.yev",
    "text_equality_after_a_choice.yev",
    "text_equality_reads_every_byte.yev",
    "text_equality_through_a_parameter.yev",
    "text_is_not_a_number.yev",
    "text_keeps_whitespace.yev",
    "text_length_counts_bytes.yev",
    "text_length_of_a_number.yev",
    "text_slice_inside_a_character.yev",
    "text_slice_is_a_range_of_bytes.yev",
    "text_slice_needs_a_string.yev",
    "text_slice_past_the_end.yev",
    "text_slice_that_ends_before_it_starts.yev",
    "the_body_between_reads_nothing_the_inner_one_reads.yev",
    "the_defers_of_a_stopped_task_run_last_in_first_out.yev",
    "the_name_of_a_deprecated_function_may_not_be_bound.yev",
    "the_name_of_a_deprecated_function_may_not_be_passed.yev",
    "trait_method_call.yev",
    "tuple_literal_and_elements.yev",
    "tuple_position_out_of_range.yev",
    "tuple_type_mismatch.yev",
    "two_parameters_with_two_clauses.yev",
    "two_positions_in_a_row.yev",
    "two_senders_change_an_actors_state_once_per_message.yev",
    "two_shared_borrows_are_allowed.yev",
    "two_tasks_exchange_a_value_through_a_channel.yev",
    "two_templates_forward_to_each_other_and_terminate.yev",
    "two_types_through_one_generic_function.yev",
    "type_mismatch.yev",
    "type_parameter_has_no_equality_yet.yev",
    "typed_declarations.yev",
    "uint128_above_int64.yev",
    "unknown_type.yev",
    "var_reassignment.yev",
    "vector_is_a_list.yev",
    "whitespace_free.yev",
    "wide_integer_suffix.yev",
    "with_timeout_answers_none_when_the_operation_is_too_slow.yev",
    "with_timeout_answers_the_result_of_an_operation_that_finishes_in_time.yev",
    "with_timeout_inside_a_branch_is_refused.yev",
    "with_timeout_needs_a_function.yev",
    "with_timeout_needs_a_function_that_takes_nothing.yev",
];

/// The `binding` lines the resolver writes over those cases, pinned: the same number the form's own
/// test pins, because a scope that binds a name and a resolver that writes it are the same fact.
const BINDINGS: usize = 838;

fn cases() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "yev").then_some(path)
        })
        .collect();
    paths.sort();
    paths
}

fn resolver() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/resolver/resolve.yev"),
    )
    .expect("the resolver is there")
}

/// What `yev <command>` writes for a case, or nothing when it refuses it.
fn run(compiler: &str, path: &Path) -> Option<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg(compiler)
        .arg(path)
        .output()
        .expect("the compiler runs");
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

#[test]
fn the_resolver_writes_the_scopes_and_items_stage_zero_writes() {
    let directory = common::scratch("bootstrap-resolve");
    let stream = directory.join("tokens.txt");
    let program = directory.join("resolve.yev");
    std::fs::write(
        &program,
        resolver().replace("/yev/resolver/tokens.txt", &stream.display().to_string()),
    )
    .expect("the resolver is written");
    let binary = directory.join("resolve");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the resolver builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut compared = 0usize;
    let mut scoped = 0usize;
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut items = 0usize;
    let mut bindings = 0usize;
    let mut used = 0usize;
    let mut reads = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Some(form) = run("resolve", &path) else {
            continue;
        };
        let Some(tokens) = run("tokens", &path) else {
            continue;
        };
        compared += 1;
        std::fs::write(&stream, &tokens).expect("the stream is written");
        let answered = common::output(&binary, None).expect("the resolver runs");
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !answered.status.success() {
            defects.push(format!(
                "{name}: the resolver stopped: {}",
                String::from_utf8_lossy(&answered.stderr)
                    .lines()
                    .next()
                    .unwrap_or_default()
            ));
            continue;
        }
        let lines = |text: &str, prefix: &str| -> Vec<String> {
            text.lines()
                .filter(|line| line.starts_with(prefix))
                .map(|line| line.to_string())
                .collect()
        };
        // The items are compared for every case the pass answers.
        let want_items = lines(&form, "item ");
        let got_items = lines(&written, "item ");
        items += got_items.len();
        if got_items != want_items {
            defects.push(difference(&name, "item", &want_items, &got_items));
        }
        // The reads are compared by name and span, which is what a read is: what it resolves to is the
        // next part of the section and is not written yet. The span is compared because a comparison
        // that took the name alone could not tell a read recorded at one offset from the same read at
        // another, and two reads of the same name in the wrong order looked like an agreement.
        if USED.contains(&name.as_str()) {
            used += 1;
            let want_reads: Vec<String> = form
                .lines()
                .filter(|line| line.starts_with("use "))
                .map(|line| line.split(' ').take(3).collect::<Vec<_>>().join(" "))
                .collect();
            let got_reads: Vec<String> = written
                .lines()
                .filter(|line| line.starts_with("use "))
                .map(|line| line.split(' ').take(3).collect::<Vec<_>>().join(" "))
                .collect();
            reads += got_reads.len();
            if got_reads != want_reads {
                defects.push(difference(&name, "use", &want_reads, &got_reads));
            }
        }
        if !SCOPED.contains(&name.as_str()) {
            continue;
        }
        scoped += 1;
        seen.insert(name.clone());
        // A scope and the names it binds are one thing, in one order: the bindings follow the scope
        // they belong to and come before the scopes written inside it. A comparison that collected the
        // scope lines and the item lines and left the bindings out would pass on a form with no
        // bindings at all, which is what it did until a `let` was written.
        let want_named: Vec<String> = form
            .lines()
            .filter(|line| line.starts_with("scope ") || line.starts_with("  binding "))
            .map(|line| line.to_string())
            .collect();
        let got_named: Vec<String> = written
            .lines()
            .filter(|line| line.starts_with("scope ") || line.starts_with("  binding "))
            .map(|line| line.to_string())
            .collect();
        bindings += got_named
            .iter()
            .filter(|line| line.starts_with("  binding "))
            .count();
        let mut want_all = want_named.clone();
        want_all.extend(want_items.iter().cloned());
        let mut got_all = got_named.clone();
        got_all.extend(got_items.iter().cloned());
        if got_all != want_all {
            defects.push(difference(
                &name,
                "scope, binding and item",
                &want_all,
                &got_all,
            ));
        }
    }
    assert!(
        defects.is_empty(),
        "the resolver does not answer what Stage 0 answers:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        cases().len(),
        CASES,
        "the corpus is not the size it was measured at"
    );
    assert_eq!(compared, COMPARED, "the cases this comparison covers moved");
    assert_eq!(
        scoped,
        SCOPED.len(),
        "a case on the list was not compared, which means it is not a case the pass answers"
    );
    for name in SCOPED {
        assert!(
            seen.contains(name),
            "`{name}` is on the list of cases whose scopes are compared and the corpus does not have it"
        );
    }
    assert_eq!(items, ITEMS, "the item lines the resolver writes moved");
    assert_eq!(
        bindings, BINDINGS,
        "the binding lines the resolver writes moved"
    );
    assert_eq!(
        used,
        USED.len(),
        "a case on the reads list was not compared"
    );
    assert_eq!(reads, READS, "the reads the resolver writes moved");
}

/// The first line that differs, named by the section it is in: a comparison that collected nothing
/// from one side would otherwise pass, and the line that stopped agreeing is the one worth reading.
fn difference(name: &str, section: &str, want: &[String], got: &[String]) -> String {
    match want
        .iter()
        .zip(got.iter())
        .position(|(want, got)| want != got)
    {
        Some(index) => format!(
            "{name}: {section} line {} is {:?} where Stage 0 says {:?}",
            index + 1,
            got.get(index).map(String::as_str).unwrap_or(""),
            want.get(index).map(String::as_str).unwrap_or("")
        ),
        None => format!(
            "{name}: the resolver wrote {} {section} lines where Stage 0 has {}",
            got.len(),
            want.len()
        ),
    }
}
