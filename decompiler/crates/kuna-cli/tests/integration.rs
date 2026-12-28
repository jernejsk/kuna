// Shared integration-test executable. Process-sensitive tests stay separate.
#[path = "embedded_objects_cli.rs"]
mod embedded_objects_cli;
#[path = "arcompact_cli.rs"]
mod arcompact_cli;
#[path = "cxx_allocation_operators.rs"]
mod cxx_allocation_operators;

#[path = "ppc32_computed_lr.rs"]
mod ppc32_computed_lr;
#[path = "mips_elf_selection.rs"]
mod mips_elf_selection;
#[path = "return_branch_cli.rs"]
mod return_branch_cli;
#[path = "riscv_zcmp.rs"]
mod riscv_zcmp;
mod common;
#[path = "android_call_refs.rs"]
mod android_call_refs;
#[path = "android_call_output.rs"]
mod android_call_output;
#[path = "android_jni.rs"]
mod android_jni;
#[path = "rust_signature_summary.rs"]
mod rust_signature_summary;
#[path = "sparc_prologue_start.rs"]
mod sparc_prologue_start;

#[path = "rust_empty_match.rs"]
mod rust_empty_match;

#[path = "function_pointer_namespaces.rs"]
mod function_pointer_namespaces;

#[path = "dwarf_namespaces.rs"]
mod dwarf_namespaces;

#[path = "dwarf_member_layout.rs"]
mod dwarf_member_layout;

#[path = "local_array_bits.rs"]
mod local_array_bits;

#[path = "array_record.rs"]
mod array_record;

#[path = "aif_lea_padding.rs"]
mod aif_lea_padding;

#[path = "switchextent_cli.rs"]
mod switchextent_cli;

#[path = "outline_report_cli.rs"]
mod outline_report_cli;

#[path = "ambiguous_selector_cli.rs"]
mod ambiguous_selector_cli;

#[path = "declared_bytes_cli.rs"]
mod declared_bytes_cli;

#[path = "argument_errors_cli.rs"]
mod argument_errors_cli;

#[path = "archive_members_cli.rs"]
mod archive_members_cli;

#[path = "assert_callee.rs"]
mod assert_callee;
#[path = "varhomes_copied_back.rs"]
mod varhomes_copied_back;
#[path = "assert_named_data.rs"]
mod assert_named_data;
#[path = "stated_jump_targets.rs"]
mod stated_jump_targets;

#[path = "assert_import.rs"]
mod assert_import;

#[path = "array_member_bits.rs"]
mod array_member_bits;

#[path = "mapped_array_bits.rs"]
mod mapped_array_bits;

#[path = "array_source_bits.rs"]
mod array_source_bits;

#[path = "relocated_table_c.rs"]
mod relocated_table_c;

#[path = "conditional_register_lifetimes.rs"]
mod conditional_register_lifetimes;

#[path = "conditional_stack_bytes.rs"]
mod conditional_stack_bytes;
#[path = "arm_conditional_switch.rs"]
mod arm_conditional_switch;
#[path = "arm_constant_shift.rs"]
mod arm_constant_shift;
#[path = "wide_shift_emission.rs"]
mod wide_shift_emission;
#[path = "wrap_add_emission.rs"]
mod wrap_add_emission;

#[path = "arm_float_arguments.rs"]
mod arm_float_arguments;

#[path = "arm_float_returns.rs"]
mod arm_float_returns;

#[path = "narrow_args.rs"]
mod narrow_args;

#[path = "narrow_ret.rs"]
mod narrow_ret;

#[path = "prefersplit_scope.rs"]
mod prefersplit_scope;

#[path = "arm_frame_retain.rs"]
mod arm_frame_retain;
#[path = "arm_frame_pool.rs"]
mod arm_frame_pool;
#[path = "arm_frame_switch.rs"]
mod arm_frame_switch;

#[path = "arm_interwork_cli.rs"]
mod arm_interwork_cli;
#[path = "closure_cli.rs"]
mod closure_cli;
#[path = "dataptr_cli.rs"]
mod dataptr_cli;
#[path = "thumbdyn_cli.rs"]
mod thumbdyn_cli;

#[path = "arm_isa_cli.rs"]
mod arm_isa_cli;

#[path = "arm_variadic_returns.rs"]
mod arm_variadic_returns;

#[path = "cut_division_cli.rs"]
mod cut_division_cli;

#[path = "arm_veneer_tailcall.rs"]
mod arm_veneer_tailcall;

#[path = "arm_wrapper_returns.rs"]
mod arm_wrapper_returns;

#[path = "kept_argument_returns.rs"]
mod kept_argument_returns;

#[path = "thumb_forwarded_return.rs"]
mod thumb_forwarded_return;

#[path = "arm_xref_roots.rs"]
mod arm_xref_roots;

#[path = "thumbswitch_guards.rs"]
mod thumbswitch_guards;

#[path = "asserted_enum_layout.rs"]
mod asserted_enum_layout;

#[path = "assert_format_isolate.rs"]
mod assert_format_isolate;

#[path = "baseline_cli.rs"]
mod baseline_cli;

#[path = "test_selection_cli.rs"]
mod test_selection_cli;

#[path = "broken_pipe.rs"]
mod broken_pipe;

#[path = "tail_variables_cli.rs"]
mod tail_variables_cli;

#[path = "forloop_visible_read.rs"]
mod forloop_visible_read;

#[path = "collected_terms_cli.rs"]
mod collected_terms_cli;

#[path = "buildstamp_cli.rs"]
mod buildstamp_cli;

#[path = "call_array_extent.rs"]
mod call_array_extent;

#[path = "sparc_delay_slot_storage.rs"]
mod sparc_delay_slot_storage;

#[path = "call_wide.rs"]
mod call_wide;

#[path = "call_result_high_word_reads.rs"]
mod call_result_high_word_reads;

#[path = "call_result_pair_returns.rs"]
mod call_result_pair_returns;

#[path = "callee_memory_lifetimes.rs"]
mod callee_memory_lifetimes;

#[path = "caller_stack_cli.rs"]
mod caller_stack_cli;

#[path = "castnarrow_round_trip.rs"]
mod castnarrow_round_trip;
#[path = "sdivpow2_round_trip.rs"]
mod sdivpow2_round_trip;
#[path = "selectarith_round_trip.rs"]
mod selectarith_round_trip;
#[path = "strlenscan_round_trip.rs"]
mod strlenscan_round_trip;
#[path = "repstring_round_trip.rs"]
mod repstring_round_trip;
#[path = "stringcalls_round_trip.rs"]
mod stringcalls_round_trip;
#[path = "exitjoin_round_trip.rs"]
mod exitjoin_round_trip;
#[path = "exitthread_round_trip.rs"]
mod exitthread_round_trip;
#[path = "retbranch_round_trip.rs"]
mod retbranch_round_trip;

#[path = "coff_strings.rs"]
mod coff_strings;

#[path = "coldentry_source_boundary.rs"]
mod coldentry_source_boundary;

#[path = "compact_switch_cli.rs"]
mod compact_switch_cli;
#[path = "switch_self_loop_cli.rs"]
mod switch_self_loop_cli;
#[path = "open_dispatch.rs"]
mod open_dispatch;
#[path = "indirect_dispatch.rs"]
mod indirect_dispatch;

#[path = "contiguous_byte_frame.rs"]
mod contiguous_byte_frame;

#[path = "cookie_pointer_return_271.rs"]
mod cookie_pointer_return_271;

#[path = "blobs_cli.rs"]
mod blobs_cli;

#[path = "crypto_cli.rs"]
mod crypto_cli;

#[path = "ctypes_per_arch.rs"]
mod ctypes_per_arch;

#[path = "decompile_budget_cli.rs"]
mod decompile_budget_cli;

#[path = "new_reader_cli.rs"]
mod new_reader_cli;

#[path = "dos_dgroup_cli.rs"]
mod dos_dgroup_cli;

#[path = "dos_fpuemu_cli.rs"]
mod dos_fpuemu_cli;

#[path = "dos_pcmemory_cli.rs"]
mod dos_pcmemory_cli;

#[path = "cortexm_device_cli.rs"]
mod cortexm_device_cli;

#[path = "volatileshape_cli.rs"]
mod volatileshape_cli;

#[path = "dos_mz_cli.rs"]
mod dos_mz_cli;

#[path = "dos_exit_cli.rs"]
mod dos_exit_cli;

#[path = "dos_extent_cli.rs"]
mod dos_extent_cli;

#[path = "raw_arm_discovery.rs"]
mod raw_arm_discovery;

#[path = "raw_thumb_extent.rs"]
mod raw_thumb_extent;

#[path = "memory_map_cli.rs"]
mod memory_map_cli;

#[path = "decompile_cli.rs"]
mod decompile_cli;

#[path = "decompile_graph_cli.rs"]
mod decompile_graph_cli;

#[path = "decompile_json_cli.rs"]
mod decompile_json_cli;

#[path = "tail_callee_batch_cli.rs"]
mod tail_callee_batch_cli;

#[path = "function_warnings_cli.rs"]
mod function_warnings_cli;

#[path = "decompile_project_cli.rs"]
mod decompile_project_cli;

#[path = "direct_call_return.rs"]
mod direct_call_return;

#[path = "disassemble_cli.rs"]
mod disassemble_cli;

#[path = "divopt_modulo_cli.rs"]
mod divopt_modulo_cli;

#[path = "elf_definition_selectors.rs"]
mod elf_definition_selectors;

#[path = "elf_symbol_aliases.rs"]
mod elf_symbol_aliases;

#[path = "elfv1_entries.rs"]
mod elfv1_entries;

#[path = "pe_without_entry.rs"]
mod pe_without_entry;

#[path = "elfv1_imports.rs"]
mod elfv1_imports;

#[path = "emitted_bitcasts.rs"]
mod emitted_bitcasts;

#[path = "emitted_label_statements.rs"]
mod emitted_label_statements;

#[path = "emitted_object_types.rs"]
mod emitted_object_types;

#[path = "emitted_pointer_arguments.rs"]
mod emitted_pointer_arguments;

#[path = "entry_ret_dispatch_cli.rs"]
mod entry_ret_dispatch_cli;

#[path = "entry_selectors.rs"]
mod entry_selectors;

#[path = "pool_number_cli.rs"]
mod pool_number_cli;
#[path = "selection_files_cli.rs"]
mod selection_files_cli;
#[path = "rva_selection_cli.rs"]
mod rva_selection_cli;
#[path = "define_function_spellings_cli.rs"]
mod define_function_spellings_cli;
#[path = "boundaries_cli.rs"]
mod boundaries_cli;

#[path = "explicit_branch_assertion_cli.rs"]
mod explicit_branch_assertion_cli;

#[path = "fid_cli.rs"]
mod fid_cli;

#[path = "bsim_cli.rs"]
mod bsim_cli;

#[path = "fid_db_status_cli.rs"]
mod fid_db_status_cli;

#[path = "flirt_make_cli.rs"]
mod flirt_make_cli;

#[path = "float_unordered_compare.rs"]
mod float_unordered_compare;

#[path = "float_precision.rs"]
mod float_precision;

#[path = "function_boundary_return_cli.rs"]
mod function_boundary_return_cli;

#[path = "global_load_guard.rs"]
mod global_load_guard;

#[path = "global_pointee.rs"]
mod global_pointee;

#[path = "globalorder_cli.rs"]
mod globalorder_cli;

#[path = "indexed_stack_stores.rs"]
mod indexed_stack_stores;

#[path = "install_skill_cli.rs"]
mod install_skill_cli;

#[path = "limits_cli.rs"]
mod limits_cli;

#[path = "local_name_batch.rs"]
mod local_name_batch;

#[path = "local_stack_views.rs"]
mod local_stack_views;

#[path = "library_names.rs"]
mod library_names;

#[path = "libgcc_divdi3.rs"]
mod libgcc_divdi3;

#[path = "rettriangle_round_trip.rs"]
mod rettriangle_round_trip;

#[path = "retshape_round_trip.rs"]
mod retshape_round_trip;
#[path = "guardfold_round_trip.rs"]
mod guardfold_round_trip;
#[path = "errtail_round_trip.rs"]
mod errtail_round_trip;
#[path = "voidtailloop_round_trip.rs"]
mod voidtailloop_round_trip;
#[path = "looplead_round_trip.rs"]
mod looplead_round_trip;

#[path = "armtail_round_trip.rs"]
mod armtail_round_trip;

#[path = "boolret_round_trip.rs"]
mod boolret_round_trip;
#[path = "boolrettree_round_trip.rs"]
mod boolrettree_round_trip;

#[path = "bitswitch_round_trip.rs"]
mod bitswitch_round_trip;

#[path = "rangetest_round_trip.rs"]
mod rangetest_round_trip;

#[path = "chainassoc_round_trip.rs"]
mod chainassoc_round_trip;
#[path = "loopcontinuehead_round_trip.rs"]
mod loopcontinuehead_round_trip;
#[path = "loopexitcond_round_trip.rs"]
mod loopexitcond_round_trip;
#[path = "busywait_round_trip.rs"]
mod busywait_round_trip;
#[path = "nesteddo_round_trip.rs"]
mod nesteddo_round_trip;
#[path = "latchthread_round_trip.rs"]
mod latchthread_round_trip;
#[path = "looptestlocator_round_trip.rs"]
mod looptestlocator_round_trip;
#[path = "looptestcount_round_trip.rs"]
mod looptestcount_round_trip;
#[path = "loopinit_round_trip.rs"]
mod loopinit_round_trip;
#[path = "looptestwrap_round_trip.rs"]
mod looptestwrap_round_trip;
#[path = "loopexittail_round_trip.rs"]
mod loopexittail_round_trip;
#[path = "nestedexit_round_trip.rs"]
mod nestedexit_round_trip;
#[path = "tailelse_round_trip.rs"]
mod tailelse_round_trip;
#[path = "tailjoin_round_trip.rs"]
mod tailjoin_round_trip;
#[path = "flaghoist_round_trip.rs"]
mod flaghoist_round_trip;
#[path = "testsink_round_trip.rs"]
mod testsink_round_trip;
#[path = "threadguard_round_trip.rs"]
mod threadguard_round_trip;
#[path = "teststep_round_trip.rs"]
mod teststep_round_trip;
#[path = "forstep_round_trip.rs"]
mod forstep_round_trip;
#[path = "headsink_round_trip.rs"]
mod headsink_round_trip;
#[path = "stdiomacro_round_trip.rs"]
mod stdiomacro_round_trip;
#[path = "looptestsplit_round_trip.rs"]
mod looptestsplit_round_trip;
#[path = "looptestbody_round_trip.rs"]
mod looptestbody_round_trip;
#[path = "testjoin_round_trip.rs"]
mod testjoin_round_trip;
#[path = "testjoin_entry_round_trip.rs"]
mod testjoin_entry_round_trip;

#[path = "dropjump_round_trip.rs"]
mod dropjump_round_trip;

#[path = "callkeep_round_trip.rs"]
mod callkeep_round_trip;

#[path = "sign_field_cli.rs"]
mod sign_field_cli;
#[path = "ptrptr_round_trip.rs"]
mod ptrptr_round_trip;

#[path = "argkeep_round_trip.rs"]
mod argkeep_round_trip;

#[path = "tailform_round_trip.rs"]
mod tailform_round_trip;
#[path = "tailclaim_round_trip.rs"]
mod tailclaim_round_trip;

#[path = "tailform_noreturn_round_trip.rs"]
mod tailform_noreturn_round_trip;
#[path = "fatalchain_round_trip.rs"]
mod fatalchain_round_trip;
#[path = "flag_select_round_trip.rs"]
mod flag_select_round_trip;
#[path = "chain_select_round_trip.rs"]
mod chain_select_round_trip;
#[path = "iteexpr_round_trip.rs"]
mod iteexpr_round_trip;

#[path = "return_copy_clone.rs"]
mod return_copy_clone;

#[path = "stable_local_names.rs"]
mod stable_local_names;

#[path = "loop_cursor_initializer.rs"]
mod loop_cursor_initializer;
#[path = "macho_trie_names_cli.rs"]
mod macho_trie_names_cli;

#[path = "mapped_array_c.rs"]
mod mapped_array_c;

#[path = "mapped_decode_failure.rs"]
mod mapped_decode_failure;

#[path = "mapped_flow_boundary.rs"]
mod mapped_flow_boundary;

#[path = "mixed_tail_returns.rs"]
mod mixed_tail_returns;

#[path = "tail_return_widths.rs"]
mod tail_return_widths;

#[path = "mips_stub_noreturn.rs"]
mod mips_stub_noreturn;

#[path = "macho_alias_names_cli.rs"]
mod macho_alias_names_cli;

#[path = "name_miss_cli.rs"]
mod name_miss_cli;

#[path = "narrow_extension.rs"]
mod narrow_extension;

#[path = "narrow_switch_labels.rs"]
mod narrow_switch_labels;
#[path = "narrow_compare_emission.rs"]
mod narrow_compare_emission;
#[path = "narrow_multiply_emission.rs"]
mod narrow_multiply_emission;

#[path = "narrow_zext_returns.rs"]
mod narrow_zext_returns;

#[path = "noreturn_wrapper.rs"]
mod noreturn_wrapper;

#[path = "option_name_cli.rs"]
mod option_name_cli;

#[path = "overlapbranch_cli.rs"]
mod overlapbranch_cli;

#[path = "own_register_returns.rs"]
mod own_register_returns;

#[path = "pair_return_halves.rs"]
mod pair_return_halves;

#[path = "parameter_name_replay.rs"]
mod parameter_name_replay;

#[path = "partial_global_load_guard.rs"]
mod partial_global_load_guard;

#[path = "passthrough_overstated.rs"]
mod passthrough_overstated;
#[path = "passthrough_own_return.rs"]
mod passthrough_own_return;

#[path = "pltlocal_cli.rs"]
mod pltlocal_cli;
#[path = "prepared_return.rs"]
mod prepared_return;

#[path = "pointer_table_strings.rs"]
mod pointer_table_strings;

#[path = "pool_fallthrough.rs"]
mod pool_fallthrough;

#[path = "ppc64_delayed_constant_switch.rs"]
mod ppc64_delayed_constant_switch;

#[path = "powerpc_isa_selection.rs"]
mod powerpc_isa_selection;

#[path = "push_immediate_ret_cli.rs"]
mod push_immediate_ret_cli;

#[path = "pushed_stack_bytes.rs"]
mod pushed_stack_bytes;

#[path = "read_fixups_cli.rs"]
mod read_fixups_cli;

#[path = "read_provenance_cli.rs"]
mod read_provenance_cli;

#[path = "recursive_records_cli.rs"]
mod recursive_records_cli;

#[path = "register_lifetime_assertions.rs"]
mod register_lifetime_assertions;

#[path = "register_pair_params.rs"]
mod register_pair_params;

#[path = "register_parameter_replay.rs"]
mod register_parameter_replay;

#[path = "relocation_diagnostics.rs"]
mod relocation_diagnostics;

#[path = "relocrebase_be.rs"]
mod relocrebase_be;

#[path = "retcallchain_cli.rs"]
mod retcallchain_cli;

#[path = "runtime_hints_cli.rs"]
mod runtime_hints_cli;

#[path = "saved_xmm_msabi.rs"]
mod saved_xmm_msabi;

#[path = "signed_stack_index.rs"]
mod signed_stack_index;

#[path = "soft_float_typed_calls.rs"]
mod soft_float_typed_calls;

#[path = "sourcelang_macho_cli.rs"]
mod sourcelang_macho_cli;

#[path = "swift_call_cli.rs"]
mod swift_call_cli;

#[path = "spilled_stack_stores.rs"]
mod spilled_stack_stores;

#[path = "split_struct_params.rs"]
mod split_struct_params;

#[path = "stack_store_halves_cli.rs"]
mod stack_store_halves_cli;

#[path = "sse_minss_cli.rs"]
mod sse_minss_cli;

#[path = "stack_alias_preservation.rs"]
mod stack_alias_preservation;

#[path = "stack_chk_fail_local.rs"]
mod stack_chk_fail_local;

#[path = "stack_float_snapshot.rs"]
mod stack_float_snapshot;

#[path = "register_locals_json.rs"]
mod register_locals_json;
#[path = "local_reference_json.rs"]
mod local_reference_json;

#[path = "stack_object_discovery.rs"]
mod stack_object_discovery;

#[path = "stack_object_lifetimes.rs"]
mod stack_object_lifetimes;

#[path = "stack_parameter_lifetimes.rs"]
mod stack_parameter_lifetimes;

#[path = "stack_home_aliases.rs"]
mod stack_home_aliases;

#[path = "stack_struct.rs"]
mod stack_struct;

#[path = "store_alias.rs"]
mod store_alias;

#[path = "store_copy_effects.rs"]
mod store_copy_effects;

#[path = "repeated_global_pointer_stores.rs"]
mod repeated_global_pointer_stores;

#[path = "stored_return_values.rs"]
mod stored_return_values;
#[path = "forced_return_callers.rs"]
mod forced_return_callers;

#[path = "structmerge_flow.rs"]
mod structmerge_flow;

#[path = "strings_cli.rs"]
mod strings_cli;

#[path = "subcommand_help.rs"]
mod subcommand_help;

#[path = "switch_default_pointer.rs"]
mod switch_default_pointer;

#[path = "switch_return_paths.rs"]
mod switch_return_paths;

#[path = "syscall_memory_cli.rs"]
mod syscall_memory_cli;

#[path = "syscall_regs_cli.rs"]
mod syscall_regs_cli;

#[path = "sysreg_return_halves.rs"]
mod sysreg_return_halves;

#[path = "tail_call_returns.rs"]
mod tail_call_returns;

#[path = "target_selection_cli.rs"]
mod target_selection_cli;

#[path = "thunk_entries_cli.rs"]
mod thunk_entries_cli;

#[path = "triage_cli.rs"]
mod triage_cli;

#[path = "typed_macho_tail_cli.rs"]
mod typed_macho_tail_cli;

#[path = "typed_vtable_cli.rs"]
mod typed_vtable_cli;

#[path = "unpack_cli.rs"]
mod unpack_cli;

#[path = "unpack_pklite_cli.rs"]
mod unpack_pklite_cli;

#[path = "unstructured_goto_cli.rs"]
mod unstructured_goto_cli;

#[path = "svd_cli.rs"]
mod svd_cli;

#[path = "variadic_return_register.rs"]
mod variadic_return_register;

#[path = "variadic_secondary_reader.rs"]
mod variadic_secondary_reader;

#[path = "variadic_xmm_whole.rs"]
mod variadic_xmm_whole;

#[path = "volatile_loads_cli.rs"]
mod volatile_loads_cli;

#[path = "volatile_qualifiers_cli.rs"]
mod volatile_qualifiers_cli;

#[path = "wide_element_strings.rs"]
mod wide_element_strings;

#[path = "wide_string32_literals.rs"]
mod wide_string32_literals;

#[path = "wrapped_stack_aggregate.rs"]
mod wrapped_stack_aggregate;

#[path = "x64_syscall_memory.rs"]
mod x64_syscall_memory;

#[path = "xref_body_ownership.rs"]
mod xref_body_ownership;

#[path = "xrefs_address_pairs.rs"]
mod xrefs_address_pairs;

#[path = "xrefs_cli.rs"]
mod xrefs_cli;

#[path = "xrefs_data_refs_cli.rs"]
mod xrefs_data_refs_cli;

#[path = "xrefs_fileset_entry.rs"]
mod xrefs_fileset_entry;

#[path = "dyld_follow_images.rs"]
mod dyld_follow_images;

#[path = "xrefs_got_call.rs"]
mod xrefs_got_call;

#[path = "xrefs_got_slots.rs"]
mod xrefs_got_slots;
#[path = "xrefs_ppc64_toc.rs"]
mod xrefs_ppc64_toc;

#[path = "xrefs_low_page.rs"]
mod xrefs_low_page;

#[path = "xrefs_own_export_plt.rs"]
mod xrefs_own_export_plt;

#[path = "xrefs_switch_case_calls.rs"]
mod xrefs_switch_case_calls;

#[path = "xrefs_unflagged_cli.rs"]
mod xrefs_unflagged_cli;

#[path = "xrefs_unread_tables.rs"]
mod xrefs_unread_tables;

#[path = "zero_extended_returns.rs"]
mod zero_extended_returns;

#[path = "zext_pair_returns.rs"]
mod zext_pair_returns;

#[path = "common_allocation_cli.rs"]
mod common_allocation_cli;

#[path = "thumb_entry_it_cli.rs"]
mod thumb_entry_it_cli;

#[path = "call_outparam_snapshot.rs"]
mod call_outparam_snapshot;

#[path = "global_load_call_order.rs"]
mod global_load_call_order;
#[path = "integer_float_rounding.rs"]
mod integer_float_rounding;
#[path = "guarded_local_read.rs"]
mod guarded_local_read;

#[path = "indirect_value_arguments.rs"]
mod indirect_value_arguments;

#[path = "global_aggregate_store.rs"]
mod global_aggregate_store;

#[path = "multireg_call_inputs.rs"]
mod multireg_call_inputs;

#[path = "mips_got_nostub.rs"]
mod mips_got_nostub;

#[path = "narrow_register_inputs.rs"]
mod narrow_register_inputs;
#[path = "float_field_slices.rs"]
mod float_field_slices;

#[path = "float_storage_truncation.rs"]
mod float_storage_truncation;

#[path = "dwarf_reference_arguments.rs"]
mod dwarf_reference_arguments;

#[path = "fortran_fatal_diagnostics.rs"]
mod fortran_fatal_diagnostics;

#[path = "dwarf_array_bounds.rs"]
mod dwarf_array_bounds;

#[path = "wide_right_shift.rs"]
mod wide_right_shift;

#[path = "float_subword_bits.rs"]
mod float_subword_bits;

#[path = "x87_custom_storage.rs"]
mod x87_custom_storage;

#[path = "dwarf_complex_values.rs"]
mod dwarf_complex_values;
#[path = "project_direct_globals.rs"]
mod project_direct_globals;

#[path = "x87_empty_return.rs"]
mod x87_empty_return;

#[path = "windows_stack_argument_alignment.rs"]
mod windows_stack_argument_alignment;
#[path = "windows_types.rs"]
mod windows_types;

#[path = "imported_data_identifiers.rs"]
mod imported_data_identifiers;
#[path = "import_tested_args.rs"]
mod import_tested_args;
#[path = "dwarf_linkage_calls.rs"]
mod dwarf_linkage_calls;
#[path = "dwarf_name_chars.rs"]
mod dwarf_name_chars;
#[path = "project_named_globals.rs"]
mod project_named_globals;
#[path = "x87_register_payload.rs"]
mod x87_register_payload;

#[path = "x87_free_operands.rs"]
mod x87_free_operands;

#[path = "prototype_inputs.rs"]
mod prototype_inputs;
#[path = "prototype_call_mechanisms.rs"]
mod prototype_call_mechanisms;
#[path = "ppc64_global_entry_toc.rs"]
mod ppc64_global_entry_toc;
#[path = "qualified_storage_addresses.rs"]
mod qualified_storage_addresses;
#[path = "qualified_import_storage.rs"]
mod qualified_import_storage;

#[path = "readonly_leaf_stack.rs"]
mod readonly_leaf_stack;

#[path = "global_array_bit_transfers.rs"]
mod global_array_bit_transfers;

#[path = "project_assertion_status.rs"]
mod project_assertion_status;

#[path = "x87_integer_conversions_native.rs"]
mod x87_integer_conversions_native;

#[path = "float_pointer_storage.rs"]
mod float_pointer_storage;

#[path = "stack_union_components.rs"]
mod stack_union_components;

#[path = "dwarf_overlapping_locals.rs"]
mod dwarf_overlapping_locals;

#[path = "float_literal_width.rs"]
mod float_literal_width;

#[path = "project_call_declarations.rs"]
mod project_call_declarations;

#[path = "project_unit_calls.rs"]
mod project_unit_calls;

#[path = "project_registers.rs"]
mod project_registers;

#[path = "parameter_spill_reuse.rs"]
mod parameter_spill_reuse;

#[path = "declared_callee_pop.rs"]
mod declared_callee_pop;

#[path = "declared_data_range.rs"]
mod declared_data_range;

#[path = "declared_pointer_frame_alias.rs"]
mod declared_pointer_frame_alias;
#[path = "project_function_linkage.rs"]
mod project_function_linkage;

#[path = "aggregate_storage_cast.rs"]
mod aggregate_storage_cast;

#[path = "x87_native_returns.rs"]
mod x87_native_returns;

#[path = "x86_bound_checks.rs"]
mod x86_bound_checks;

#[path = "floating_stack_bytes.rs"]
mod floating_stack_bytes;

#[path = "aggregate_interior_address.rs"]
mod aggregate_interior_address;

#[path = "aggregate_scalar_bitcasts.rs"]
mod aggregate_scalar_bitcasts;

#[path = "float_integer_truncation.rs"]
mod float_integer_truncation;

#[path = "intermediate_float_rounding.rs"]
mod intermediate_float_rounding;

#[path = "pointer_slot_casts.rs"]
mod pointer_slot_casts;

#[path = "ptradd_absolute_index.rs"]
mod ptradd_absolute_index;

#[path = "implied_word_casts.rs"]
mod implied_word_casts;

#[path = "indexed_descriptor_pointer.rs"]
mod indexed_descriptor_pointer;

#[path = "float_call_storage.rs"]
mod float_call_storage;

#[path = "locked_scalar_declarations.rs"]
mod locked_scalar_declarations;

#[path = "pointer_storage_literals.rs"]
mod pointer_storage_literals;

#[path = "anonymous_record_definitions.rs"]
mod anonymous_record_definitions;

#[path = "overlapping_stack_assertions.rs"]
mod overlapping_stack_assertions;

#[path = "named_member_bits.rs"]
mod named_member_bits;

#[path = "usepoint_pointer_constants.rs"]
mod usepoint_pointer_constants;

#[path = "pe_data_exports.rs"]
mod pe_data_exports;
#[path = "pe_ordinal_exports.rs"]
mod pe_ordinal_exports;

#[path = "stack_allocations.rs"]
mod stack_allocations;

#[path = "stack_allocations_isa.rs"]
mod stack_allocations_isa;

#[path = "stack_allocations_ia16.rs"]
mod stack_allocations_ia16;

#[path = "stack_allocations_abi.rs"]
mod stack_allocations_abi;

#[path = "float_nan_quieting.rs"]
mod float_nan_quieting;

#[path = "storage_load_transfers.rs"]
mod storage_load_transfers;

#[path = "ppc32_imports.rs"]
mod ppc32_imports;

#[path = "ppc32_pic_calls.rs"]
mod ppc32_pic_calls;

#[path = "ppc32_pic_abi.rs"]
mod ppc32_pic_abi;
#[path = "ppc32_pic_note.rs"]
mod ppc32_pic_note;

#[path = "compact_json.rs"]
mod compact_json;
#[path = "coverage_cli.rs"]
mod coverage_cli;

#[path = "rust_probestack.rs"]
mod rust_probestack;

#[path = "highslice_guard.rs"]
mod highslice_guard;

#[path = "rust_null_pointer.rs"]
mod rust_null_pointer;

#[path = "joined_callback_return.rs"]
mod joined_callback_return;

#[path = "integer_field_extract.rs"]
mod integer_field_extract;

#[path = "go_store_value.rs"]
mod go_store_value;
#[path = "go_pointer_arithmetic.rs"]
mod go_pointer_arithmetic;
#[path = "go_stack_abi.rs"]
mod go_stack_abi;
#[path = "go_string_forwarders.rs"]
mod go_string_forwarders;
#[path = "call_table_cli.rs"]
mod call_table_cli;

#[path = "rust_integer_conversions.rs"]
mod rust_integer_conversions;

#[path = "rust_boolean_conversions.rs"]
mod rust_boolean_conversions;

#[path = "rust_boolean_expressions.rs"]
mod rust_boolean_expressions;

#[path = "scalar_call_results.rs"]
mod scalar_call_results;

#[path = "call_argument_extensions.rs"]
mod call_argument_extensions;

#[path = "calleereginputs_custom.rs"]
mod calleereginputs_custom;

#[path = "rust_store_value.rs"]
mod rust_store_value;

#[path = "rust_pointer_index.rs"]
mod rust_pointer_index;

#[path = "rust_array_index.rs"]
mod rust_array_index;

#[path = "rust_array_address.rs"]
mod rust_array_address;

#[path = "rust_array_decay.rs"]
mod rust_array_decay;

#[path = "rust_array_constant.rs"]
mod rust_array_constant;

#[path = "rust_array_init.rs"]
mod rust_array_init;

#[path = "high_address_branches.rs"]
mod high_address_branches;

#[path = "mips_import_flow.rs"]
mod mips_import_flow;
#[path = "octeon_elf32.rs"]
mod octeon_elf32;

#[path = "qualified_call.rs"]
mod qualified_call;

#[path = "bitfield_byte_pull.rs"]
mod bitfield_byte_pull;

#[path = "powerpc_apu_selection.rs"]
mod powerpc_apu_selection;

#[path = "elf_unwind.rs"]
mod elf_unwind;

#[path = "e500_arguments.rs"]
mod e500_arguments;

#[cfg(feature = "jvm")]
#[path = "jvm_cli.rs"]
mod jvm_cli;

#[path = "cvf_trace.rs"]
mod cvf_trace;

#[path = "dynamic_sp_merge.rs"]
mod dynamic_sp_merge;

#[path = "mips_weak_imports.rs"]
mod mips_weak_imports;

#[path = "nullable_relocations.rs"]
mod nullable_relocations;

#[path = "call_site_prototype.rs"]
mod call_site_prototype;
#[path = "homespill_assert.rs"]
mod homespill_assert;
#[path = "prototype_calls.rs"]
mod prototype_calls;

#[path = "xrefs_immutable_got.rs"]
mod xrefs_immutable_got;

#[path = "types_header.rs"]
mod types_header;

#[path = "bitfield_layout_cli.rs"]
mod bitfield_layout_cli;

#[path = "assert_storage_names.rs"]
mod assert_storage_names;
#[path = "bounds_checked_prototypes.rs"]
mod bounds_checked_prototypes;

#[path = "post_call_resume.rs"]
mod post_call_resume;

#[path = "avr_ptr_machine_cast.rs"]
mod avr_ptr_machine_cast;

#[path = "calleereadarg_forwarded.rs"]
mod calleereadarg_forwarded;

#[path = "varargsave_stdarg.rs"]
mod varargsave_stdarg;

#[path = "compactc_cli.rs"]
mod compactc_cli;

#[path = "tokens_cli.rs"]
mod tokens_cli;

#[path = "deadtail_round_trip.rs"]
mod deadtail_round_trip;
#[path = "memstated_round_trip.rs"]
mod memstated_round_trip;
#[path = "guardwin_round_trip.rs"]
mod guardwin_round_trip;
#[path = "varhomes_cli.rs"]
mod varhomes_cli;
#[path = "keil_long_helpers.rs"]
mod keil_long_helpers;

#[path = "arm_init_mode_cli.rs"]
mod arm_init_mode_cli;

#[path = "printf_pad_cli.rs"]
mod printf_pad_cli;

#[path = "i386_extern_call_cli.rs"]
mod i386_extern_call_cli;

#[path = "arm_aeabi_cli.rs"]
mod arm_aeabi_cli;

#[path = "raw_endless_loop_cli.rs"]
mod raw_endless_loop_cli;

#[path = "raw_arm_starts_cli.rs"]
mod raw_arm_starts_cli;

#[path = "format_contradiction_cli.rs"]
mod format_contradiction_cli;
#[path = "thumb_named_facts_cli.rs"]
mod thumb_named_facts_cli;

#[path = "arm_long_division_cli.rs"]
mod arm_long_division_cli;

#[path = "asm_debug_info_cli.rs"]
mod asm_debug_info_cli;

#[path = "arith_idioms_cli.rs"]
mod arith_idioms_cli;

#[path = "raw_pool_constants_cli.rs"]
mod raw_pool_constants_cli;

#[path = "unmapped_volatile_cli.rs"]
mod unmapped_volatile_cli;
#[path = "natural_ops_cli.rs"]
mod natural_ops_cli;

#[path = "stack_only_parameter_cli.rs"]
mod stack_only_parameter_cli;
#[path = "bit_helpers_cli.rs"]
mod bit_helpers_cli;

#[path = "aarch64_addv_cli.rs"]
mod aarch64_addv_cli;

#[path = "register_pieces_cli.rs"]
mod register_pieces_cli;

#[path = "sized_prologue_cli.rs"]
mod sized_prologue_cli;

#[path = "reciprocal_carry_cli.rs"]
mod reciprocal_carry_cli;

#[path = "seen_truncation_cli.rs"]
mod seen_truncation_cli;

#[path = "narrow_count_cli.rs"]
mod narrow_count_cli;
#[path = "loop_index_cli.rs"]
mod loop_index_cli;

#[path = "device_read_return_cli.rs"]
mod device_read_return_cli;
#[path = "unnamed_format_cli.rs"]
mod unnamed_format_cli;
#[path = "one_record_cli.rs"]
mod one_record_cli;

#[path = "kept_argument_cli.rs"]
mod kept_argument_cli;

#[path = "known_callee_cli.rs"]
mod known_callee_cli;

#[path = "i386_stack_arguments_cli.rs"]
mod i386_stack_arguments_cli;
#[path = "two_word_switch_cli.rs"]
mod two_word_switch_cli;

#[path = "whole_results_cli.rs"]
mod whole_results_cli;
#[path = "passed_through_arguments_cli.rs"]
mod passed_through_arguments_cli;

#[path = "register_list_cli.rs"]
mod register_list_cli;

#[path = "match_names_cli.rs"]
mod match_names_cli;

#[path = "constant_switch_cli.rs"]
mod constant_switch_cli;

#[path = "bool_argument_cli.rs"]
mod bool_argument_cli;

#[path = "kept_registers_cli.rs"]
mod kept_registers_cli;

#[path = "printed_widths_cli.rs"]
mod printed_widths_cli;

#[path = "arith_shapes_cli.rs"]
mod arith_shapes_cli;

#[path = "entry_garbage_cli.rs"]
mod entry_garbage_cli;

#[path = "object_constants_cli.rs"]
mod object_constants_cli;

#[path = "written_for_a_call_cli.rs"]
mod written_for_a_call_cli;

#[path = "aarch64_word_writes_cli.rs"]
mod aarch64_word_writes_cli;

#[path = "settled_switch_cli.rs"]
mod settled_switch_cli;

#[path = "compared_widths_cli.rs"]
mod compared_widths_cli;

#[path = "edx_left_as_found_cli.rs"]
mod edx_left_as_found_cli;

#[path = "guard_above_a_loop_cli.rs"]
mod guard_above_a_loop_cli;

#[path = "handed_on_register_cli.rs"]
mod handed_on_register_cli;

#[path = "joined_constant_switch_cli.rs"]
mod joined_constant_switch_cli;

#[path = "jump_target_garbage_cli.rs"]
mod jump_target_garbage_cli;

#[path = "kept_constant_cli.rs"]
mod kept_constant_cli;

#[path = "loop_switch_cli.rs"]
mod loop_switch_cli;

#[path = "lowered_switch_value_cli.rs"]
mod lowered_switch_value_cli;

#[path = "result_pieces_cli.rs"]
mod result_pieces_cli;

#[path = "returned_width_cli.rs"]
mod returned_width_cli;

#[path = "undefined_tail_call_cli.rs"]
mod undefined_tail_call_cli;

#[path = "least_int_cli.rs"]
mod least_int_cli;

#[path = "leftovers_on_a_path_cli.rs"]
mod leftovers_on_a_path_cli;

#[path = "minus_product_cli.rs"]
mod minus_product_cli;

#[path = "restarted_table_cli.rs"]
mod restarted_table_cli;

#[path = "settled_table_cli.rs"]
mod settled_table_cli;

#[path = "split_register_argument_cli.rs"]
mod split_register_argument_cli;

#[path = "table_row_labels_cli.rs"]
mod table_row_labels_cli;

#[path = "unknown_byte_extension_cli.rs"]
mod unknown_byte_extension_cli;

#[path = "unread_place_cli.rs"]
mod unread_place_cli;

#[path = "jumped_with_register_cli.rs"]
mod jumped_with_register_cli;

#[path = "unmentioned_register_cli.rs"]
mod unmentioned_register_cli;

#[path = "freed_register_cli.rs"]
mod freed_register_cli;

#[path = "hidden_result_tree_cli.rs"]
mod hidden_result_tree_cli;

#[path = "kept_past_a_switch_cli.rs"]
mod kept_past_a_switch_cli;

#[path = "masked_table_cli.rs"]
mod masked_table_cli;

#[path = "narrow_result_cli.rs"]
mod narrow_result_cli;

#[path = "number_not_bool_cli.rs"]
mod number_not_bool_cli;

#[path = "shared_switch_entry_cli.rs"]
mod shared_switch_entry_cli;

#[path = "signed_join_cli.rs"]
mod signed_join_cli;

#[path = "unread_past_a_pad_cli.rs"]
mod unread_past_a_pad_cli;

#[path = "unsigned_operand_cli.rs"]
mod unsigned_operand_cli;

#[path = "vector_constant_cli.rs"]
mod vector_constant_cli;

#[path = "wider_use_cli.rs"]
mod wider_use_cli;

#[path = "zero_shift_cli.rs"]
mod zero_shift_cli;

#[path = "entry_eax_cli.rs"]
mod entry_eax_cli;

#[path = "known_states_cli.rs"]
mod known_states_cli;

#[path = "masked_use_cli.rs"]
mod masked_use_cli;

#[path = "negative_long_cli.rs"]
mod negative_long_cli;

#[path = "nested_switch_break_cli.rs"]
mod nested_switch_break_cli;

#[path = "number_added_to_cli.rs"]
mod number_added_to_cli;

#[path = "i386_long_division_cli.rs"]
mod i386_long_division_cli;

#[path = "kept_over_calls_cli.rs"]
mod kept_over_calls_cli;

#[path = "moved_result_cli.rs"]
mod moved_result_cli;

#[path = "number_field_cli.rs"]
mod number_field_cli;

#[path = "odd_width_shift_cli.rs"]
mod odd_width_shift_cli;

#[path = "partial_byte_cli.rs"]
mod partial_byte_cli;

#[path = "reused_cut_cli.rs"]
mod reused_cut_cli;

#[path = "switch_temporary_cli.rs"]
mod switch_temporary_cli;

#[path = "provable_arguments_cli.rs"]
mod provable_arguments_cli;

#[path = "alignment_pads_cli.rs"]
mod alignment_pads_cli;

#[path = "popped_argument_cli.rs"]
mod popped_argument_cli;

#[path = "signed_long_division_cli.rs"]
mod signed_long_division_cli;

#[path = "char_byte_division_cli.rs"]
mod char_byte_division_cli;

#[path = "first_test_value_cli.rs"]
mod first_test_value_cli;

#[path = "signed_sum_cli.rs"]
mod signed_sum_cli;

#[path = "member_sign_cli.rs"]
mod member_sign_cli;

#[path = "pushed_over_call_cli.rs"]
mod pushed_over_call_cli;

#[path = "guarded_tables_cli.rs"]
mod guarded_tables_cli;

#[path = "leftover_beside_zero_cli.rs"]
mod leftover_beside_zero_cli;

#[path = "table_label_constants_cli.rs"]
mod table_label_constants_cli;

#[path = "returned_as_passed_cli.rs"]
mod returned_as_passed_cli;

#[path = "bool_member_cli.rs"]
mod bool_member_cli;

#[path = "guard_sense_cli.rs"]
mod guard_sense_cli;

#[path = "merged_index_cli.rs"]
mod merged_index_cli;

#[path = "extension_sign_cli.rs"]
mod extension_sign_cli;

#[path = "load_beside_call_cli.rs"]
mod load_beside_call_cli;

#[path = "tested_after_call_cli.rs"]
mod tested_after_call_cli;

#[path = "late_tables_cli.rs"]
mod late_tables_cli;

#[path = "signed_carry_cli.rs"]
mod signed_carry_cli;

#[path = "check_before_switch_cli.rs"]
mod check_before_switch_cli;

#[path = "passed_on_byte_cli.rs"]
mod passed_on_byte_cli;

#[path = "widest_demand_cli.rs"]
mod widest_demand_cli;

#[path = "kept_over_a_row_cli.rs"]
mod kept_over_a_row_cli;

#[path = "vector_leftover_cli.rs"]
mod vector_leftover_cli;

#[path = "narrowed_parameter_cli.rs"]
mod narrowed_parameter_cli;

#[path = "kept_in_a_loop_cli.rs"]
mod kept_in_a_loop_cli;

#[path = "widened_table_cli.rs"]
mod widened_table_cli;

#[path = "swapped_byte_cli.rs"]
mod swapped_byte_cli;

#[path = "callee_words_cli.rs"]
mod callee_words_cli;

#[path = "left_in_registers_cli.rs"]
mod left_in_registers_cli;

#[path = "finished_structure_cli.rs"]
mod finished_structure_cli;

#[path = "unsigned_result_cli.rs"]
mod unsigned_result_cli;

#[path = "zero_extended_select_cli.rs"]
mod zero_extended_select_cli;

#[path = "returned_word_cli.rs"]
mod returned_word_cli;

#[path = "selector_value_cli.rs"]
mod selector_value_cli;

#[path = "wide_argument_cli.rs"]
mod wide_argument_cli;

#[path = "kept_over_trees_cli.rs"]
mod kept_over_trees_cli;

#[path = "two_empty_blocks_cli.rs"]
mod two_empty_blocks_cli;

#[path = "three_byte_sign_cli.rs"]
mod three_byte_sign_cli;

#[path = "edx_leftover_cli.rs"]
mod edx_leftover_cli;

#[path = "ones_below_cli.rs"]
mod ones_below_cli;

#[path = "own_states_cli.rs"]
mod own_states_cli;

#[path = "reordered_rows_cli.rs"]
mod reordered_rows_cli;

#[path = "number_as_bool_cli.rs"]
mod number_as_bool_cli;

#[path = "moved_argument_cli.rs"]
mod moved_argument_cli;

#[path = "void_callee_leftover_cli.rs"]
mod void_callee_leftover_cli;

#[path = "copy_beside_wide_write_cli.rs"]
mod copy_beside_wide_write_cli;

#[path = "saved_parameter_cli.rs"]
mod saved_parameter_cli;

#[path = "dwarf_frame_base.rs"]
mod dwarf_frame_base;

#[path = "thumb_plt_entry.rs"]
mod thumb_plt_entry;

#[path = "known_selector_cli.rs"]
mod known_selector_cli;

#[path = "masked_parts_cli.rs"]
mod masked_parts_cli;

#[path = "entry_path_cli.rs"]
mod entry_path_cli;

#[path = "wide_product_cli.rs"]
mod wide_product_cli;

#[path = "unread_result_cli.rs"]
mod unread_result_cli;

#[path = "narrow_compare_cli.rs"]
mod narrow_compare_cli;

#[path = "number_slot_cli.rs"]
mod number_slot_cli;

#[path = "equal_tails_cli.rs"]
mod equal_tails_cli;

#[path = "signed_result_cli.rs"]
mod signed_result_cli;

#[path = "second_register_cli.rs"]
mod second_register_cli;

#[path = "return_address_cli.rs"]
mod return_address_cli;

#[path = "wide_result_cli.rs"]
mod wide_result_cli;

#[path = "split_result_cli.rs"]
mod split_result_cli;

#[path = "returned_argument_cli.rs"]
mod returned_argument_cli;

#[path = "deep_tree_cli.rs"]
mod deep_tree_cli;

#[path = "returned_whole_cli.rs"]
mod returned_whole_cli;

#[path = "two_returns_cli.rs"]
mod two_returns_cli;

#[path = "merged_parts_cli.rs"]
mod merged_parts_cli;

#[path = "unsigned_product_cli.rs"]
mod unsigned_product_cli;

#[path = "wide_hand_on_cli.rs"]
mod wide_hand_on_cli;

#[path = "one_row_cli.rs"]
mod one_row_cli;

#[path = "leftover_remainder_cli.rs"]
mod leftover_remainder_cli;

#[path = "shifted_index_cli.rs"]
mod shifted_index_cli;

#[path = "sign_of_product_cli.rs"]
mod sign_of_product_cli;

#[path = "byte_beside_bool_cli.rs"]
mod byte_beside_bool_cli;

#[path = "five_or_nothing_cli.rs"]
mod five_or_nothing_cli;

#[path = "library_word_cli.rs"]
mod library_word_cli;

#[path = "number_piece_cli.rs"]
mod number_piece_cli;

#[path = "dropped_check_cli.rs"]
mod dropped_check_cli;

#[path = "pair_in_place_cli.rs"]
mod pair_in_place_cli;

#[path = "tested_and_passed_cli.rs"]
mod tested_and_passed_cli;

#[path = "negative_index_cli.rs"]
mod negative_index_cli;

#[path = "unlabelled_row_cli.rs"]
mod unlabelled_row_cli;

#[path = "loop_counter_switch_cli.rs"]
mod loop_counter_switch_cli;

#[path = "lost_carry_cli.rs"]
mod lost_carry_cli;

#[path = "default_value_cli.rs"]
mod default_value_cli;

#[path = "import_argument_cli.rs"]
mod import_argument_cli;

#[path = "part_beside_whole_cli.rs"]
mod part_beside_whole_cli;

#[path = "narrow_result_shift_cli.rs"]
mod narrow_result_shift_cli;

#[path = "own_register_cli.rs"]
mod own_register_cli;

#[path = "tested_part_cli.rs"]
mod tested_part_cli;

#[path = "given_arguments_cli.rs"]
mod given_arguments_cli;

#[path = "unused_place_cli.rs"]
mod unused_place_cli;

#[path = "odd_sign_extension_cli.rs"]
mod odd_sign_extension_cli;

#[path = "upper_half_first_cli.rs"]
mod upper_half_first_cli;
