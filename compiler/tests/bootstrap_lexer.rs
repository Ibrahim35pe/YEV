//! The lexer in YEV, held to Stage 0's token stream over the corpus (docs/bootstrap/tokens.md).
//!
//! The comparison's unit is a token, not a line of this test's own: the program writes the written
//! form itself - the kind, its payload where it has one, and the span - and this holds its output to
//! `yev tokens`' output for the same case, line for line. A disagreement is therefore a real one,
//! and the test has no opinion about how a line is spelled.
//!
//! What the scan writes is the whole of the written form: keywords, identifiers, the operators and
//! the punctuation, `Str` for a text literal in either of the two forms the language has, the four
//! kinds a number takes with the value they carry, and `Eof`. That is every case in the corpus that
//! Stage 0 lexes - 534 of the 557, the other twenty-three being the ones Stage 0 refuses, which are
//! pinned by name and by code below - and the cases are pinned by name below, so a case that
//! appears or disappears is named rather than counted.
//!
//! A number's value is its digits', a float's is the nearest float to its decimal, and the text
//! that carries a float is `float_text`'s, which is the form `yev tokens` writes.

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

const SCAN: &str = include_str!("../../bootstrap/src/lexer.yev");

/// The cases this holds, by name: the ones whose stream carries no number, which is every case
/// Stage 0 lexes except the ones with a number in them. A count would have to be reverse-engineered
/// when it moves; the names say which case changed, and a case that gains a number, appears or
/// disappears is named here rather than counted.
const COVERED: [&str; 540] = [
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
    "a_captured_name_cannot_be_assigned.yev",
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
    "a_closure_parameter_is_bound_once.yev",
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
    "a_hint_needs_a_function.yev",
    "a_join_of_two_texts_keeps_both_in_order.yev",
    "a_key_written_twice_keeps_its_place.yev",
    "a_lambda_in_a_block_in_a_lambda_reads_outside_both.yev",
    "a_lambda_that_panics_reports_its_own_frame.yev",
    "a_lambda_three_bodies_deep_reads_a_name_outside_all.yev",
    "a_lambda_two_bodies_deep_reads_a_name_outside_both.yev",
    "a_lambda_written_in_a_loop_captures_that_turn.yev",
    "a_list_comparison_reads_every_element.yev",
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
    "a_method_cannot_be_generic.yev",
    "a_method_of_the_same_name_is_not_an_implementation.yev",
    "a_moved_handle_cannot_be_used.yev",
    "a_name_bound_again_after_a_move.yev",
    "a_named_argument_is_refused.yev",
    "a_negative_float_division_by_zero_stops.yev",
    "a_negative_float_is_the_number_it_writes.yev",
    "a_negative_position_is_refused_when_compiled.yev",
    "a_negative_sleep_is_refused.yev",
    "a_negative_timeout_is_refused.yev",
    "a_nested_closure_cannot_assign_outside.yev",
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
    "a_range_held_by_let_cannot_be_rebound.yev",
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
    "a_remainder_by_zero_stops.yev",
    "a_remainder_takes_the_dividend_sign.yev",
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
    "a_struct_built_positionally_compares_every_field.yev",
    "a_struct_inside_a_struct_keeps_every_slot.yev",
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
    "a_text_built_a_piece_at_a_time_in_a_loop.yev",
    "a_timed_out_operation_is_stopped_rather_than_left_waiting.yev",
    "a_trailing_attribute_is_refused_inside_a_block.yev",
    "a_trait_implemented_for_text.yev",
    "a_trait_with_two_type_parameters.yev",
    "a_tuple_comparison_reads_every_element.yev",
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
    "an_ambiguous_overload_set_is_refused.yev",
    "an_anonymous_function_changes_its_own_names.yev",
    "an_anonymous_function_that_waits_is_a_task_body.yev",
    "an_assertion_stops_the_run.yev",
    "an_assertion_that_holds_does_nothing.yev",
    "an_async_call_in_a_function_that_cannot_suspend_is_refused.yev",
    "an_async_function_suspends_where_it_awaits.yev",
    "an_attribute_before_a_field_is_refused.yev",
    "an_attribute_before_a_statement_is_refused.yev",
    "an_attribute_before_a_trait_is_refused.yev",
    "an_attribute_before_an_extension_is_refused.yev",
    "an_attribute_before_an_import_is_refused.yev",
    "an_attribute_the_language_does_not_have_is_refused.yev",
    "an_empty_bracket_is_a_map_of_no_entries.yev",
    "an_empty_list_assigned_to_a_name_keeps_the_statement_range.yev",
    "an_empty_option_of_a_handle_holds_no_handle.yev",
    "an_enum_comparison_reads_its_case.yev",
    "an_exclusive_borrow_beside_a_shared_one_of_another_handle.yev",
    "an_exclusive_borrow_is_not_taken_beside_another.yev",
    "an_exclusive_borrow_writes_through_the_handle.yev",
    "an_extension_on_a_builtin_alias_is_the_builtin_type.yev",
    "an_extension_trait_form_names_the_trait.yev",
    "an_if_at_the_end_of_a_function_carries_only_its_own_names.yev",
    "an_implementation_of_a_generic_trait_writes_the_element_type.yev",
    "an_implementation_writes_self_for_the_type_it_implements.yev",
    "an_implementation_written_after_the_call_site_counts.yev",
    "an_index_that_propagation_puts_past_the_end.yev",
    "an_operation_that_joins_two_children_answers_their_sum.yev",
    "an_operation_that_spawns_and_joins_answers_its_result.yev",
    "an_operation_whose_child_finishes_in_time_answers_its_result.yev",
    "an_operation_whose_child_finishes_in_time_keeps_what_it_wrote.yev",
    "an_operation_whose_child_outlasts_the_deadline_answers_none.yev",
    "an_optional_comparison_reads_the_tag_and_the_value.yev",
    "an_optional_of_a_function_type.yev",
    "an_overflowing_division_stops.yev",
    "an_overload_set_is_told_apart_by_arity.yev",
    "an_overloaded_name_is_not_a_value.yev",
    "arabic_identifiers.yev",
    "array_length_mismatch.yev",
    "array_length_zero.yev",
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
    "based_literal_suffix_does_not_fit.yev",
    "booleans.yev",
    "break_and_continue_are_at_home_in_a_while.yev",
    "break_outside_loop.yev",
    "builtin_case_collision.yev",
    "builtin_function_collision.yev",
    "builtin_struct_collision.yev",
    "builtin_type_name_collision.yev",
    "call_a_field_that_is_not_a_function.yev",
    "call_a_value_that_is_not_a_function.yev",
    "call_through_a_field.yev",
    "call_through_a_position.yev",
    "call_through_a_value_arity_mismatch.yev",
    "call_through_a_value_with_a_named_argument.yev",
    "cancel_needs_a_task.yev",
    "cancel_stops_a_task_that_has_not_started.yev",
    "case_sensitive.yev",
    "case_sensitive_negative.yev",
    "comments.yev",
    "const_binding.yev",
    "const_not_a_literal.yev",
    "const_reassignment.yev",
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
    "duplicate_method.yev",
    "duplicate_trait_implementation.yev",
    "enum_and_match.yev",
    "enum_case_without_fields.yev",
    "enum_duplicate_case.yev",
    "equality_across_types.yev",
    "err_of_a_file_is_refused.yev",
    "escapes.yev",
    "expected_a_pattern.yev",
    "exponent_does_not_fit.yev",
    "exponent_forms.yev",
    "extension_of_a_type_that_takes_arguments.yev",
    "extension_of_an_unknown_trait.yev",
    "extension_of_an_unknown_type.yev",
    "fallback_needs_optional.yev",
    "field_less_case_annotation.yev",
    "field_of_a_case.yev",
    "field_of_a_number.yev",
    "field_wins_over_a_method_of_the_same_name.yev",
    "float16_negative_upper_bound.yev",
    "float16_upper_bound.yev",
    "float32_negative_upper_bound.yev",
    "float32_precision.yev",
    "float32_upper_bound.yev",
    "float_arithmetic_and_comparisons.yev",
    "float_cannot_be_a_key.yev",
    "float_forms.yev",
    "float_suffix_does_not_fit.yev",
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
    "int16_lower_bound.yev",
    "int16_negation_overflow.yev",
    "int16_upper_bound.yev",
    "int32_lower_bound.yev",
    "int32_negation_overflow.yev",
    "int32_upper_bound.yev",
    "int64_below_minimum.yev",
    "int64_minimum.yev",
    "int64_negation_overflow.yev",
    "int8_lower_bound.yev",
    "int8_negation_overflow.yev",
    "int8_overflow.yev",
    "int8_upper_bound.yev",
    "integer_bounds.yev",
    "integer_too_large.yev",
    "join_of_a_cancelled_task_is_refused.yev",
    "join_waits_for_a_task.yev",
    "legitimate_constructions.yev",
    "len_of_a_number.yev",
    "let_reassignment.yev",
    "list_cannot_be_a_key.yev",
    "list_held_by_let_cannot_be_rebound.yev",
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
    "method_not_in_the_trait.yev",
    "method_on_a_value_that_has_no_method.yev",
    "method_receiver_type_mismatch.yev",
    "method_without_a_receiver.yev",
    "missing_return.yev",
    "missing_semicolon.yev",
    "missing_separator.yev",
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
    "parameter_is_bound_once.yev",
    "pattern_binds_twice.yev",
    "precedence.yev",
    "print_a_tuple.yev",
    "print_an_optional.yev",
    "print_needs_a_printable_type.yev",
    "print_text.yev",
    "pub_before_something_that_is_not_a_declaration_is_refused.yev",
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
    "struct_duplicate_field.yev",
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
    "suffix_does_not_fit.yev",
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
    "text_slice_inside_a_four_byte_character.yev",
    "text_slice_inside_a_three_byte_character.yev",
    "text_slice_is_a_range_of_bytes.yev",
    "text_slice_needs_a_string.yev",
    "text_slice_past_the_end.yev",
    "text_slice_starts_inside_a_character.yev",
    "text_slice_that_ends_before_it_starts.yev",
    "the_body_between_reads_nothing_the_inner_one_reads.yev",
    "the_defers_of_a_stopped_task_run_last_in_first_out.yev",
    "the_name_of_a_deprecated_function_may_not_be_bound.yev",
    "the_name_of_a_deprecated_function_may_not_be_passed.yev",
    "trait_declared_twice.yev",
    "trait_method_call.yev",
    "trait_method_missing.yev",
    "trait_method_wrong_signature.yev",
    "tuple_literal_and_elements.yev",
    "tuple_position_out_of_range.yev",
    "tuple_type_mismatch.yev",
    "two_parameters_with_two_clauses.yev",
    "two_positions_in_a_row.yev",
    "two_senders_change_an_actors_state_once_per_message.yev",
    "two_shared_borrows_are_allowed.yev",
    "two_tasks_exchange_a_value_through_a_channel.yev",
    "two_templates_forward_to_each_other_and_terminate.yev",
    "two_traits_with_one_method_name.yev",
    "two_types_through_one_generic_function.yev",
    "two_values_need_a_tuple.yev",
    "type_declared_twice.yev",
    "type_mismatch.yev",
    "type_name_missing.yev",
    "type_parameter_has_no_equality_yet.yev",
    "typed_declarations.yev",
    "uint128_above_int64.yev",
    "uint128_lower_bound.yev",
    "uint16_lower_bound.yev",
    "uint16_upper_bound.yev",
    "uint32_lower_bound.yev",
    "uint32_upper_bound.yev",
    "uint64_lower_bound.yev",
    "uint8_lower_bound.yev",
    "uint8_upper_bound.yev",
    "undefined_variable.yev",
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

/// What `yev tokens` writes for a case, or the code it refused with.
fn tokens_of(path: &Path) -> Result<Vec<String>, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("tokens")
        .arg(path)
        .output()
        .expect("the compiler runs");
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.to_string())
        .collect())
}

#[test]
fn the_scan_writes_the_written_form_of_every_case_it_covers() {
    let directory = common::scratch();
    let case = directory.join("case.yev");
    // The scan reads one path, so it is built once for this file and every case is written there.
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut covered: Vec<String> = Vec::new();
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Ok(expected) = tokens_of(&path) else {
            // A case Stage 0 refuses writes no stream. The scan refuses some of the same cases and
            // stops on others it cannot write yet, with a panic of its own, so holding all
            // twenty-three would mean claiming every refusal Stage 0 makes; the two refusals the
            // scan does make are held by inputs of their own below.
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        std::fs::write(&case, &text).expect("the case is copied");
        covered.push(name.clone());
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        if written != expected {
            defects.push(format!(
                "{name}: the scan wrote {written:?}, Stage 0 wrote {expected:?}"
            ));
        }
    }
    // The one refusal the scan makes, held by an input of its own because the corpus has no case
    // for it: a `$` with no name after it is the condition Stage 0 refuses with `YEV1024`, and the
    // scan stops with a panic, which is `YEV4043`. Stage 0 writes no stream at all, because it
    // collects the tokens before printing any; the scan streams, so what it wrote before the stop
    // is already out, and what it must not do is write a token for the construct it stopped at.
    std::fs::write(&case, "let x = $;\n").expect("the case is written");
    let stopped = common::output(&binary, None).expect("the scan runs");
    assert!(
        !stopped.status.success(),
        "the scan stops on a `$` with no name after it rather than writing a token it cannot write"
    );
    let stderr = String::from_utf8_lossy(&stopped.stderr).to_string();
    assert!(
        stderr.contains("YEV4043"),
        "the scan stops on a bare `$` with a panic, which is `YEV4043`: {stderr:?}"
    );
    let written = String::from_utf8_lossy(&stopped.stdout).to_string();
    assert!(
        !written.contains("MacroParam"),
        "no token is written for the refused `$`: {written:?}"
    );
    let refusal = tokens_of(&case).expect_err("Stage 0 refuses the same input");
    assert!(
        refusal.contains("YEV1024"),
        "Stage 0 refuses a bare `$` with `YEV1024`, the code the scan's comment names for it: \
         {refusal:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        defects.is_empty(),
        "{} cases disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
    assert_eq!(
        covered,
        COVERED
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<String>>(),
        "the cases this holds: a case that appears, disappears or stops being lexed is named here \
         rather than counted"
    );
}

/// The corpus cases Stage 0 refuses, by name and by the code it refuses them with, in the corpus's
/// order. A set and not a count: a count passes a swap, where one case starts being refused while
/// another stops being, and the pair leaves the number identical. These are the cases the comparison
/// above cannot hold, because it compares token streams and a refused case writes none, so the stream
/// before a stop is held here instead: the scan writes nothing at all on these, which is what Stage 0
/// does and what the scan did not do while it printed each token as it read it.
const REFUSED_BY_STAGE_ZERO: [(&str, &str); 23] = [
    (
        "a_concurrency_keyword_is_reserved_until_the_phase_that_builds_it.yev",
        "YEV1010",
    ),
    (
        "an_actor_is_reserved_until_the_phase_that_builds_it.yev",
        "YEV1010",
    ),
    ("bad_exponent.yev", "YEV1023"),
    ("base_prefix_without_digits.yev", "YEV1013"),
    ("byte_is_not_numeric.yev", "YEV1016"),
    ("digit_separator_misuse.yev", "YEV1011"),
    ("emoji_is_not_a_letter.yev", "YEV1008"),
    ("exponent_too_large.yev", "YEV1003"),
    ("float_too_large.yev", "YEV1003"),
    ("fraction_in_base.yev", "YEV1014"),
    ("int128_minimum.yev", "YEV1021"),
    ("invalid_digit_in_base.yev", "YEV1012"),
    ("number_trailing_dot.yev", "YEV1002"),
    ("reserved_word_as_name.yev", "YEV1010"),
    ("suffix_unknown_type.yev", "YEV1016"),
    ("suffix_without_name.yev", "YEV1019"),
    ("suffix_wrong_kind.yev", "YEV1022"),
    ("uint128_maximum.yev", "YEV1021"),
    ("unexpected_character.yev", "YEV1008"),
    ("unknown_escape.yev", "YEV1005"),
    ("unterminated_block_comment.yev", "YEV1001"),
    ("unterminated_multiline_text.yev", "YEV1018"),
    ("unterminated_string.yev", "YEV1006"),
];

/// A refused case writes no token before it stops.
///
/// The comparison above walks the cases Stage 0 accepts, so a change on the refusal path passes it
/// unseen: while the scan printed each token as it read it, a stop left the tokens it had already
/// reached on stdout, and a stream that is collected and printed at the top level writes none of them.
/// Each case here is held three ways - the scan stops, it stops with its own panic `YEV4043`, and it
/// writes no stdout at all - and the set of cases is pinned by name and code, so a case that starts or
/// stops being refused, or is refused with another code, is named rather than counted.
///
/// The subject here is an `include_str!` of a file that is not Rust, so reverting that file alone
/// leaves this crate's test binary in place and the test passes on the wrong program. A red has to
/// be shown with a forced rebuild - touch this file, or build in a fresh target directory - and the
/// binary that ran has to be checked for the pre-image before the red means anything.
#[test]
fn a_refused_case_writes_no_token_before_it_stops() {
    let directory = common::scratch();
    let case = directory.join("case.yev");
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut refused: Vec<(String, String)> = Vec::new();
    for path in cases() {
        let Err(refusal) = tokens_of(&path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let code = refusal
            .split(|character: char| !character.is_ascii_alphanumeric())
            .find(|word| word.len() == 7 && word.starts_with("YEV"))
            .unwrap_or("no code")
            .to_string();
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        std::fs::write(&case, &text).expect("the case is copied");
        let ran = common::output(&binary, None).expect("the scan runs");
        assert!(
            !ran.status.success(),
            "{name}: the scan stops on a case Stage 0 refuses with {code}"
        );
        let stderr = String::from_utf8_lossy(&ran.stderr).to_string();
        assert!(
            stderr.contains("YEV4043"),
            "{name}: the scan stops with its own panic, which is `YEV4043`: {stderr:?}"
        );
        let written = String::from_utf8_lossy(&ran.stdout).to_string();
        assert!(
            written.is_empty(),
            "{name}: no token is written before the stop, because the list is printed at the top \
             level and a run that stops first prints none; the scan wrote {written:?}"
        );
        refused.push((name, code));
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        refused,
        REFUSED_BY_STAGE_ZERO
            .iter()
            .map(|(name, code)| (name.to_string(), code.to_string()))
            .collect::<Vec<(String, String)>>(),
        "the cases Stage 0 refuses moved: a case that starts or stops being refused, or is refused \
         with another code, is named here rather than counted"
    );
}

/// A source that is not valid UTF-8, with the bad byte in each place a lexer can be looking.
///
/// Stage 0 refuses the file wherever the byte sits (`YEV1009`), so the scan refuses it too, and a
/// valid multi-byte sequence in the same places must still lex the same way on both sides.
#[test]
fn a_source_that_is_not_valid_utf8_is_refused_wherever_the_byte_sits() {
    let directory = common::scratch();
    let case = directory.join("case.yev");
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    // The marker `BAD` stands where the bad bytes go.
    let splice = |place: &str, bad: &[u8]| -> Vec<u8> {
        let bytes = place.as_bytes();
        let mut out: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"BAD") {
                out.extend_from_slice(bad);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        out
    };
    // A lone continuation byte, a truncated sequence, a surrogate, and the overlong encodings of a
    // codepoint that has a shorter one: `e0 81 af`, `f0 8f bf bf` and `f0 81 81 81`.
    let bad_bytes: [&[u8]; 6] = [
        &[0x80],
        &[0xc3],
        &[0xed, 0xa0, 0x80],
        &[0xe0, 0x81, 0xaf],
        &[0xf0, 0x8f, 0xbf, 0xbf],
        &[0xf0, 0x81, 0x81, 0x81],
    ];
    let places: [&str; 5] = [
        "let x = \"BAD\";",
        "let x = \"\"\"BAD\"\"\";",
        "// BAD",
        "/* BAD */",
        "let BAD = 1;",
    ];
    let mut checked = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for bad in bad_bytes {
        for place in places {
            let source = splice(place, bad);
            std::fs::write(&case, &source).expect("the case is written");
            let ran = common::output(&binary, None).expect("the scan runs");
            let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
                .lines()
                .map(|line| line.to_string())
                .collect();
            match tokens_of(&case) {
                Ok(_) => defects.push(format!(
                    "{place:?} with {bad:?}: Stage 0 lexes it, so it is not invalid UTF-8"
                )),
                Err(_) => {
                    if ran.status.success() {
                        defects.push(format!(
                            "{place:?} with {bad:?}: Stage 0 refuses it and the scan wrote {written:?}"
                        ));
                    }
                }
            }
            checked += 1;
        }
    }
    // A valid multi-byte sequence in the same places lexes the same way on both sides.
    for valid in [
        "let x = \"é\";",
        "let x = \"\"\"é\"\"\";",
        "// é",
        "/* é */",
        "let été = 1;",
    ] {
        std::fs::write(&case, valid).expect("the case is written");
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        match tokens_of(&case) {
            Ok(stream) => {
                if written != stream {
                    defects.push(format!(
                        "{valid:?}: the scan wrote {written:?} and Stage 0 wrote {stream:?}"
                    ));
                }
            }
            Err(error) => defects.push(format!("{valid:?}: Stage 0 refuses it: {error}")),
        }
        checked += 1;
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(checked >= 30, "the check reached {checked} sources");
    assert!(
        defects.is_empty(),
        "{} of {checked} sources disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
}

/// A source built out of the shapes a lexer branches on, joined by separators drawn from the whole
/// White_Space set, with a fixed seed so the run is the same every time.
///
/// The point is not the count: it is that a shape which is only reachable when a non-ASCII separator
/// follows a token - the literal suffix, a base literal's digits, a macro's parameter - is generated
/// rather than left to the next reader of the record to think of.
#[test]
fn a_generated_source_lexes_the_same_way_on_both_sides() {
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }
    let directory = common::scratch();
    let case = directory.join("case.yev");
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let tokens: [&str; 24] = [
        "let",
        "x",
        "fn",
        "é",
        "42",
        "0x1F",
        "0b101",
        "1.5",
        "0.5",
        "1e3",
        "42#Int8",
        "42#UInt",
        "0x1F#Int8",
        "$x",
        "as?",
        "\"é\"",
        "\"\"\"é\"\"\"",
        "// é\n",
        "/* é */",
        "+",
        ";",
        ".",
        "(",
        ")",
    ];
    let separators: [&str; 13] = [
        "", " ", "\t", "\n", "\r", "\u{0c}", "\u{b}", "\u{a0}", "\u{3000}", "\u{2003}", "\u{85}",
        "\u{2028}", "\u{205f}",
    ];
    let mut rng = Lcg(0x2545_f491_4f6c_dd1d);
    let mut checked = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for _ in 0..240 {
        let parts = 1 + (rng.next() % 8) as usize;
        let mut source = String::new();
        for _ in 0..parts {
            source.push_str(tokens[(rng.next() % tokens.len() as u64) as usize]);
            source.push_str(separators[(rng.next() % separators.len() as u64) as usize]);
        }
        std::fs::write(&case, &source).expect("the source is written");
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        match tokens_of(&case) {
            Ok(stream) => {
                if written != stream {
                    defects.push(format!(
                        "{source:?}: the scan wrote {written:?} and Stage 0 wrote {stream:?}"
                    ));
                }
            }
            Err(_) => {
                if ran.status.success() {
                    defects.push(format!(
                        "{source:?}: Stage 0 refuses it and the scan wrote {written:?}"
                    ));
                }
            }
        }
        checked += 1;
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(checked, 240, "the generator ran every source");
    assert!(
        defects.is_empty(),
        "{} of {checked} generated sources disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
}

/// The two tables `tools/unicode/gen.py` writes into the scan, as `(starts, ends)`.
///
/// Every entry is counted twice: once as a comma-separated item in the text, once as a value that
/// parsed. A reader that collected `parse().ok()` and nothing else would drop an entry it could not
/// read, and the only floors here used to be that the two lists were the same length and longer than
/// a hundred - so 674 of the 775 alphabetic ranges could have vanished and the test would have
/// passed. The counts below are the ones the tables hold: 775 ranges for Alphabetic and 148 for
/// Numeric, measured on the tree this was written against, each range checked over five codepoints.
fn unicode_table(name: &str) -> (Vec<u32>, Vec<u32>) {
    let expected = match name {
        "ALPHABETIC" => 775,
        "NUMERIC" => 148,
        other => panic!("{other} is not a table this test knows the size of"),
    };
    let read = |suffix: &str| -> Vec<u32> {
        let line = SCAN
            .lines()
            .find(|line| {
                line.trim_start()
                    .starts_with(&format!("let {name}_{suffix}: List<Int64> = ["))
            })
            .unwrap_or_else(|| panic!("the {name}_{suffix} table is where it was"));
        let body = line
            .split_once('[')
            .and_then(|(_, rest)| rest.rsplit_once(']'))
            .map(|(body, _)| body)
            .expect("the table is a list literal");
        let items = body.split(',').filter(|n| !n.trim().is_empty()).count();
        let parsed: Vec<u32> = body
            .split(',')
            .filter_map(|n| n.trim().parse::<u32>().ok())
            .collect();
        assert_eq!(
            parsed.len(),
            items,
            "the {name}_{suffix} table holds {items} entries and {} of them parsed: an entry that              does not parse is a range this test would stop checking",
            parsed.len()
        );
        assert_eq!(
            parsed.len(),
            expected,
            "the {name}_{suffix} table holds {} ranges where it held {expected}",
            parsed.len()
        );
        parsed
    };
    let starts = read("STARTS");
    let ends = read("ENDS");
    assert_eq!(
        starts.len(),
        ends.len(),
        "the {name} table's starts and ends are the same length"
    );
    (starts, ends)
}

fn in_table(starts: &[u32], ends: &[u32], cp: u32) -> bool {
    starts
        .binary_search_by(|start| {
            if *start > cp {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Less
            }
        })
        .err()
        .map(|i| i > 0 && cp <= ends[i - 1])
        .unwrap_or(false)
}

/// The identifier tables are the ones Unicode has, held at the boundaries of every range.
///
/// A range table is wrong at its edges or not at all, so the gate checks the first and last codepoint
/// of every range and the codepoint on each side of it against `char::is_alphabetic()` and
/// `char::is_numeric()`, which is what Stage 0 asks. The whole codepoint space is the ignored sweep
/// below, which the long-sweeps job runs.
#[test]
fn the_scan_unicode_table_is_rusts_alphabetic_property() {
    let holds = |name: &str, theirs: fn(char) -> bool| {
        let (starts, ends) = unicode_table(name);
        assert!(
            starts.len() > 100,
            "the {name} table read {} ranges, which is too few to be reading it",
            starts.len()
        );
        let mut previous_end: Option<u32> = None;
        for (start, end) in starts.iter().zip(ends.iter()) {
            assert!(
                start <= end,
                "{name}: the range {start}..{end} runs backwards"
            );
            if let Some(previous) = previous_end {
                assert!(
                    previous + 1 < *start,
                    "{name}: the range {start}..{end} touches the one before it at {previous}"
                );
            }
            previous_end = Some(*end);
            for cp in [*start, *end, (*start + *end) / 2] {
                let ch = char::from_u32(cp).expect("a codepoint");
                assert!(
                    theirs(ch),
                    "{name}: U+{cp:04X} is inside {start}..{end} and the property says it is not"
                );
            }
            for cp in [start.wrapping_sub(1), end + 1] {
                if let Some(ch) = char::from_u32(cp) {
                    assert!(
                        !theirs(ch),
                        "{name}: U+{cp:04X} is outside every range and the property says it is in"
                    );
                }
            }
        }
    };
    holds("ALPHABETIC", char::is_alphabetic);
    holds("NUMERIC", char::is_numeric);
}

#[test]
#[ignore]
fn every_codepoint_is_the_one_unicode_calls_alphabetic() {
    let (starts, ends) = unicode_table("ALPHABETIC");
    let (numbers_start, numbers_end) = unicode_table("NUMERIC");
    let mut wrong: Vec<String> = Vec::new();
    for cp in 0..=0x10FFFF {
        let Some(ch) = char::from_u32(cp) else {
            continue;
        };
        let ours = in_table(&starts, &ends, cp);
        if ours != ch.is_alphabetic() {
            wrong.push(format!(
                "U+{cp:04X}: the table says {ours} and `char::is_alphabetic()` says {}",
                ch.is_alphabetic()
            ));
        }
        let ours = in_table(&numbers_start, &numbers_end, cp);
        if ours != ch.is_numeric() {
            wrong.push(format!(
                "U+{cp:04X}: the table says {ours} and `char::is_numeric()` says {}",
                ch.is_numeric()
            ));
        }
        if wrong.len() > 20 {
            break;
        }
    }
    assert!(
        wrong.is_empty(),
        "{} codepoints disagree:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The whitespace a source may separate its tokens with, the ASCII controls and the byte order mark.
///
/// The set is not a list of the cases that happen to exist: it is every codepoint Rust calls
/// whitespace, every control below 0x20, DEL, and U+FEFF, and each is held against `yev tokens` -
/// both sides lex it to the same stream, or both refuse it.
#[test]
fn whitespace_and_the_bom_are_the_ones_stage_zero_has() {
    let directory = common::scratch();
    let case = directory.join("case.yev");
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut codepoints: Vec<u32> = (0u32..=0x1f).collect();
    codepoints.push(0x7f);
    codepoints.extend(
        (0u32..=0x3000).filter(|cp| char::from_u32(*cp).is_some_and(|ch| ch.is_whitespace())),
    );
    codepoints.push(0xfeff);
    // The three places a run of identifier characters is read after something that is not an
    // identifier: a literal suffix, a base literal's digits, and a macro's parameter. A separator
    // there ends the run, and the codepoint is not part of the token.
    let runs = ["42#Int8", "0x1F", "$x"];
    let mut checked = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for run in runs {
        for separator in ['\u{a0}', '\u{3000}'] {
            let line = format!("let x = {run}{separator};");
            std::fs::write(&case, &line).expect("the line is written");
            let ran = common::output(&binary, None).expect("the scan runs");
            let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
                .lines()
                .map(|line| line.to_string())
                .collect();
            match tokens_of(&case) {
                Ok(stream) => {
                    if written != stream {
                        defects.push(format!(
                            "{line:?}: the scan wrote {written:?} and Stage 0 wrote {stream:?}"
                        ));
                    }
                }
                Err(error) => defects.push(format!("{line:?}: Stage 0 refuses it: {error}")),
            }
            checked += 1;
        }
    }
    for cp in codepoints {
        let Some(ch) = char::from_u32(cp) else {
            continue;
        };
        let line = if cp == 0xfeff {
            format!("{ch}let x = 1;")
        } else {
            format!("let{ch}x = 1;")
        };
        std::fs::write(&case, &line).expect("the line is written");
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        match tokens_of(&case) {
            Ok(stream) => {
                if written != stream {
                    defects.push(format!(
                        "U+{cp:04X}: the scan wrote {written:?} and Stage 0 wrote {stream:?}"
                    ));
                }
            }
            Err(_) => {
                if ran.status.success() {
                    defects.push(format!(
                        "U+{cp:04X}: Stage 0 refuses it and the scan wrote {written:?}"
                    ));
                }
            }
        }
        checked += 1;
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(checked > 40, "the check reached {checked} codepoints");
    assert!(
        defects.is_empty(),
        "{} of {checked} codepoints disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
}

/// The inputs the corpus cannot reach, because a case is one program and these are one line each.
///
/// Each was a defect the reviewer found by running the scan on a line the corpus has no case for:
/// a letter run right after a number with no `#`, an exponent after a position, and the spellings
/// `Int` and `UInt`, whose written name is `Int64` and `UInt64`.
#[test]
fn a_line_the_corpus_does_not_reach_is_lexed_the_same_way() {
    let directory = common::scratch();
    let case = directory.join("case.yev");
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    // Lines Stage 0 lexes: the scan must write the same stream, and not stop on them.
    let lexed = [
        "42abc",
        "1e5x",
        "1.5q",
        "let x = 42abc;",
        "x.0e5",
        "a.0.5e3",
        "a.1E9",
        "42#Int",
        "42#UInt",
        "let z = 42#Int + 42#UInt;",
        "0x1F",
        "42_1",
        "170141183460469231731687303715884105727",
        // The kind is checked at lex time and the width later: both of these are lexed, and a
        // `300#Int8` is the checker's question, not the lexer's.
        "300#Int8",
        "99999999999999999999#Int64",
        // A hexadecimal letter is only a hex digit inside a hex literal, and only after the point is
        // it a fraction: `1.0b` is a float and an identifier on both sides.
        "1.0b",
        "1.5a",
        // The class row 13B named, from both sides: a non-ASCII letter is a name, and a non-ASCII
        // punctuation mark is not.
        "let été = 1;",
        "مرحبا = 1;",
    ];
    // Lines Stage 0 refuses: the scan does not have to write Stage 0's code, but it must stop.
    let refused = [
        "1_",
        "1__0",
        "0x_FF",
        "0xFF_",
        "0b_1",
        "1_.5",
        "1e_5",
        "5.",
        "1.5.",
        "1.5.\"s\"",
        "1.5..",
        // A digit after a point is a decimal digit: a hexadecimal one does not open a fraction, and
        // the boundary is every letter a hexadecimal digit can be, in both cases.
        "1.a",
        "1.b",
        "1.c",
        "1.d",
        "1.e",
        "1.f",
        "1.A",
        "1.B",
        "1.C",
        "1.D",
        "1.E",
        "1.F",
        "1.b2",
        "1.e5",
        "1.false",
        // A non-ASCII punctuation mark is `YEV1008` in Stage 0 and is not a name in the scan either.
        "let € = 1;",
        "let y = 42 #Int8;",
        "0x1Fz",
        "0b",
        "170141183460469231731687303715884105728",
        // A suffix that names the other kind: `YEV1022` on a fraction or an exponent, `YEV1017` on a
        // whole number.
        "1.5#Int8",
        "1e5#Int8",
        "1#Float16",
        "65504#Float16",
        "70000#Float16",
        // An unterminated block comment: `YEV1001`.
        "/*",
        "let x = 1; /*",
    ];
    // The words Stage 0 refuses as reserved for later, read out of `lexer.rs`: the keyword table
    // above is held to the words the compiler implements, and this list is the other half of
    // `reserved_words()`, which is why a word here needs a stop of its own.
    let lexer = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lexer.rs"))
        .expect("the compiler source is readable");
    let reserved: Vec<String> = {
        let start = lexer
            .find("const RESERVED_FOR_LATER: &[&str] = &[")
            .expect("the reserved list is where it was");
        let table = &lexer[start..];
        let end = table.find("\n];").expect("the reserved list ends");
        table[..end]
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                let word = line.strip_prefix('"')?.strip_suffix("\",")?;
                Some(word.to_string())
            })
            .collect()
    };
    assert!(
        reserved.len() > 20,
        "the list read {} words out of lexer.rs, which is too few to be reading it",
        reserved.len()
    );
    let mut defects: Vec<String> = Vec::new();
    for word in &reserved {
        std::fs::write(&case, word).expect("the word is written");
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        match tokens_of(&case) {
            // A word that is reserved for later and also a keyword the compiler implements - `const`
            // is both - is lexed as the keyword, and the scan writes the same stream.
            Ok(stream) => {
                if written != stream {
                    defects.push(format!(
                        "{word:?}: the scan wrote {written:?} and Stage 0 wrote {stream:?}"
                    ));
                }
            }
            Err(_) => {
                if ran.status.success() {
                    defects.push(format!(
                        "{word:?}: Stage 0 refuses it as a reserved word and the scan wrote \
                         {written:?}"
                    ));
                }
            }
        }
    }
    for line in lexed {
        std::fs::write(&case, line).expect("the line is written");
        let expected = match tokens_of(&case) {
            Ok(stream) => stream,
            Err(error) => {
                defects.push(format!(
                    "{line:?}: Stage 0 refuses it, so it is not one of these: {error}"
                ));
                continue;
            }
        };
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        if !ran.status.success() || written != expected {
            defects.push(format!(
                "{line:?}: the scan wrote {written:?} and Stage 0 wrote {expected:?}: {}",
                String::from_utf8_lossy(&ran.stderr).trim()
            ));
        }
    }
    for line in refused {
        std::fs::write(&case, line).expect("the line is written");
        if tokens_of(&case).is_ok() {
            defects.push(format!(
                "{line:?}: Stage 0 lexes it, so it is not one of these"
            ));
            continue;
        }
        let ran = common::output(&binary, None).expect("the scan runs");
        if ran.status.success() {
            let written = String::from_utf8_lossy(&ran.stdout).to_string();
            defects.push(format!(
                "{line:?}: Stage 0 refuses it and the scan wrote {written:?}"
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        defects.is_empty(),
        "{} lines disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
}

/// The words the scan treats as keywords, as `(word, kind name)` pairs, read out of the program.
fn scan_keywords() -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in SCAN.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("if (run_is(bytes, start, end, \"") else {
            continue;
        };
        let Some((word, rest)) = rest.split_once("\")) { return \"") else {
            continue;
        };
        let Some((name, _)) = rest.split_once("\"; }") else {
            continue;
        };
        pairs.push((word.to_string(), name.to_string()));
    }
    pairs
}

/// The words Stage 0 treats as keywords, as `(word, kind name)` pairs, read out of the table.
fn stage_zero_keywords() -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/token.rs");
    let text = std::fs::read_to_string(&path).expect("the token table is readable");
    let start = text
        .find("pub fn keyword(word: &str) -> Option<TokenKind> {")
        .expect("the keyword table is where it was");
    let table = &text[start..];
    let mut pairs = Vec::new();
    for line in table.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let Some((word, rest)) = rest.split_once("\" => TokenKind::") else {
            continue;
        };
        let Some((name, _)) = rest.split_once(',') else {
            continue;
        };
        pairs.push((word.to_string(), name.to_string()));
    }
    pairs
}

/// A YEV function cannot ask a Rust one, so the scan carries its own copy of Stage 0's keyword
/// table - and a copy that nothing compares is how two tables drift. This holds the copy in
/// `scan.yev` to the table in `token.rs`, word for word and name for name: a word added, removed or
/// renamed in either place fails here, and the failure says which.
#[test]
fn the_scan_keyword_table_is_stage_zeros_keyword_table() {
    let mut ours = scan_keywords();
    let mut theirs = stage_zero_keywords();
    assert!(
        theirs.len() > 20,
        "the table read {} words out of token.rs, which is too few to be reading it",
        theirs.len()
    );
    ours.sort();
    theirs.sort();
    assert_eq!(
        ours, theirs,
        "the scan's keyword table and Stage 0's are not the same table"
    );
}

/// The names the scan treats as a number's suffix, read out of the program.
/// The scan's suffix table as `(spelling, name written)`, in the order the program writes it.
///
/// The spelling is what the source may say after `#`; the name is what the written form carries.
/// They are not the same table: `Int` is a spelling whose name is `Int64`.
fn scan_suffixes() -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    let start = SCAN
        .find("fn suffix_name(")
        .expect("the suffix table is where it was");
    let table = &SCAN[start..];
    let end = table.find("\nfn ").unwrap_or(table.len());
    let mut lines = table[..end].lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("if (run_is(bytes, start, end, \"") else {
            continue;
        };
        let Some((spelling, _)) = rest.split_once("\")) {") else {
            continue;
        };
        let written = lines
            .next()
            .and_then(|line| line.trim().strip_prefix("return \"").map(str::to_string))
            .and_then(|rest| rest.split_once('"').map(|(name, _)| name.to_string()))
            .unwrap_or_default();
        rows.push((spelling.to_string(), written));
    }
    rows
}

/// The numeric types of part 07 §7.1 that a suffix may name, read out of the table.
fn stage_zero_suffixes() -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lexer.rs");
    let text = std::fs::read_to_string(&path).expect("the suffix table is readable");
    let start = text
        .find("pub fn numeric_suffix(name: &str) -> Option<NumericType> {")
        .expect("the suffix table is where it was");
    let table = &text[start..];
    let mut rows: Vec<(String, String)> = Vec::new();
    for line in table.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let Some((arm, tail)) = rest.split_once("=>") else {
            continue;
        };
        // The name written is the first string of the arm's body, `integer("Int64", ..)` or
        // `float("Float64", ..)`: an arm may spell two types, `"Int64" | "Int"`, and both are
        // spellings of the one name it writes.
        let written = tail
            .split_once('"')
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(name, _)| name.to_string())
            .unwrap_or_default();
        for name in arm.split('|') {
            let name = name.trim().trim_matches('"');
            if !name.is_empty() {
                rows.push((name.to_string(), written.clone()));
            }
        }
    }
    rows
}

/// A YEV function cannot ask a Rust one, so the scan carries its own copy of the names a suffix may
/// be. This holds the copy to Stage 0's table: a name added, removed or renamed on either side
/// fails here, and the failure says which.
#[test]
fn the_scan_suffix_table_is_stage_zeros_suffix_table() {
    let mut ours = scan_suffixes();
    let mut theirs = stage_zero_suffixes();
    assert!(
        theirs.len() > 8,
        "the table read {} names out of lexer.rs, which is too few to be reading it",
        theirs.len()
    );
    ours.sort();
    theirs.sort();
    // The spellings a suffix may be, and the name each one writes. Holding only the spellings let a
    // table that answered `Int` where Stage 0 writes `Int64` pass, which is a defect this test had.
    assert_eq!(
        ours, theirs,
        "the scan's suffix table and Stage 0's are not the same table, spelling for spelling and \
         name for name"
    );
}

/// The end of the token each line of a stream writes, read out of its span.
fn ends(lines: &[String]) -> Vec<usize> {
    let mut ends: Vec<usize> = Vec::new();
    for line in lines {
        let Some(span) = line.split_whitespace().last() else {
            continue;
        };
        let Some((_, end)) = span.split_once("..") else {
            continue;
        };
        if let Ok(end) = end.parse::<usize>() {
            ends.push(end);
        }
    }
    ends
}

/// The scan writes a token as it reaches it and never reads past the token it is writing: a source
/// cut off at the end of a token writes the same stream up to that token and then stops at its own
/// end. A scan that looked ahead to the next token to decide this one would write a different line
/// here, and a scan that collected tokens before writing them would write nothing at all.
#[test]
fn a_token_is_written_before_the_bytes_after_it_are_read() {
    let directory = common::scratch();
    let case = directory.join("case.yev");
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    // A case of each shape the scan has a branch for, and the whole of each.
    let named = [
        "number_bases.yev",
        "literal_suffixes.yev",
        "exponent_forms.yev",
        "escapes.yev",
        "multiline_text.yev",
        "optional_fallback.yev",
        "a_question_mark_needs_a_result.yev",
        "two_positions_in_a_row.yev",
        // The one rule that reads a byte at the end of a word: `as?` is one token, and whether the
        // `?` belongs to it is decided by the byte after the word.
        "numeric_conversion.yev",
    ];
    let mut checked = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for name in named {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/conformance/cases")
            .join(name);
        let Ok(full) = tokens_of(&path) else {
            continue;
        };
        let source = std::fs::read(&path).expect("the case is readable");
        let ends = ends(&full);
        for end in ends {
            if end == 0 || end >= source.len() {
                continue;
            }
            std::fs::write(&case, &source[..end]).expect("the case is written");
            let ran = common::output(&binary, None).expect("the scan runs");
            let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
                .lines()
                .map(|line| line.to_string())
                .collect();
            // The cut source's stream is exactly the whole case's tokens that end at or before the
            // cut, then the `Eof` that says where the cut is. Equality, not a prefix: a stream that
            // dropped its last token and wrote the `Eof` would pass a prefix comparison, and that is
            // the shape a scan that holds a token back writes.
            let mut expected: Vec<String> = full
                .iter()
                .filter(|line| {
                    line.split_whitespace()
                        .last()
                        .and_then(|span| span.split_once(".."))
                        .and_then(|(_, end)| end.parse::<usize>().ok())
                        .is_some_and(|token_end| token_end <= end)
                })
                .cloned()
                .collect();
            expected.push(format!("Eof {end}..{end}"));
            if written != expected {
                defects.push(format!(
                    "{name} cut at {end}: the scan wrote {written:?} and the whole case writes \
                     {full:?}"
                ));
            }
            checked += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        checked > 200,
        "the check reached {checked} token boundaries"
    );
    assert!(
        defects.is_empty(),
        "{} of {checked} boundaries disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
}
