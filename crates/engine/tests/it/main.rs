mod autotext_fields;
mod comment_ids;
mod compare_source_documents;
mod content_controls;
mod date_fields;
mod doc_ole_objects;
mod doc_plain_text;
mod doc_tracked_changes;
mod docproperty_absent_counts;
mod docproperty_builtin;
mod docproperty_unknown;
mod docx_to_rtf_cell_margins;
mod drop_cap_indents;
mod edittime_field;
mod html_div_margins;
mod index_automark;
mod list_tab_clear_docx;
mod macro_packages;
#[cfg(not(target_arch = "wasm32"))]
mod mht_save;
mod odt_charts;
mod odt_fields;
mod odt_forms;
mod odt_objects;
mod odt_password;
#[cfg(not(target_arch = "wasm32"))]
mod odt_sections;
mod odt_toc;
mod page_border_surround;
mod picture_links_flow;
mod quick_tables;
mod read_layout;
mod recovery_format;
mod regroup;
mod rtf_cell_diagonals;
#[cfg(not(target_arch = "wasm32"))]
mod rtf_sections;
#[cfg(not(target_arch = "wasm32"))]
mod safe_save;
mod savedate_fields;
mod suppress_endnotes;
mod symbol_class_font;
mod text_alignment;
mod three_column_headers;
mod toc_page_numbers_only;
mod vml_picture_fill;

mod custom_labels;
mod font_gradient;
mod print_section_ranges;
mod ref_paragraph_numbers;
mod rtf_docx_compat_flags;
mod saved_view;
mod shape_reflection;
mod table_cell_options;
mod text_box_menu;
mod toc_gallery_menu;
mod xref_numbered;
