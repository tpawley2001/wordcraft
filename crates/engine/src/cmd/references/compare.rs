//! COMPARE fields (ECMA-376 Part 1 §17.16.5.11): 1 when the comparison holds, else 0.
use wordcraft_doc::para::CodeParas;

/// The result Update Field gives a COMPARE field; `None` keeps the stored result.
#[cfg_attr(not(test), allow(dead_code))] // stub: the task wires it into Update Field and removes this
pub(super) fn result(instr: &str, code: Option<&CodeParas>) -> Option<String> {
    let _ = (instr, code);
    None
}
