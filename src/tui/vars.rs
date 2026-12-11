//! The interactive half of variable collection.
//!
//! Here rather than in `core::vars`, because `core` never prompts. The
//! noninteractive boundary (`core::vars::validated_raw_values`) is `core`'s:
//! it is what create, apply and register all validate against.

use anyhow::{Result, bail};
use std::collections::HashMap;

use crate::core::template::{Template, VarType, Variable};
use crate::core::vars::validated_raw_values;
use crate::tui::prompt::{self, TextOpts};

/// Collect variable values for a template, preferring CLI-provided values
/// and falling back to interactive prompts for anything missing.
/// Shared between `fastf new` and `fastf apply`.
pub fn collect_vars(
    tmpl: &Template,
    cli_vars: &HashMap<String, String>,
) -> Result<Option<HashMap<String, String>>> {
    let mut result = HashMap::new();

    // Without a terminal a prompt can only fail, and a bare "not a terminal"
    // tells a script author nothing about what to do. Name every variable
    // that is missing at once, or the script's author meets them one failed
    // run at a time.
    if !crate::util::tty::prompt_available() {
        let missing: Vec<&Variable> = tmpl
            .variables
            .iter()
            .filter(|var| !cli_vars.contains_key(&var.slug))
            .collect();
        if !missing.is_empty() {
            anyhow::bail!("{}", missing_message(tmpl, &missing));
        }
    }

    for var in &tmpl.variables {
        if let Some(val) = cli_vars.get(&var.slug) {
            result.insert(var.slug.clone(), val.clone());
            continue;
        }

        let value = match var.var_type {
            VarType::Text => {
                // The template's default keeps the `[default]` contract: shown
                // in the prompt, taken by a bare Enter, replaced by whatever is
                // typed instead.
                let mut opts = TextOpts::new();
                if !var.default.is_empty() {
                    opts = opts.default_value(var.default.clone());
                }
                if !var.required {
                    opts = opts.allow_empty();
                }
                match prompt::text(&var.label, opts)? {
                    Some(value) => value,
                    None => return Ok(None),
                }
            }
            VarType::Select => {
                if var.options.is_empty() {
                    bail!(
                        "variable '{}' is type 'select' but has no options",
                        var.slug
                    );
                }
                let default_idx = var
                    .options
                    .iter()
                    .position(|o| o == &var.default)
                    .unwrap_or(0);
                match prompt::select(&var.label, &var.options, default_idx)? {
                    Some(idx) => var.options[idx].clone(),
                    None => return Ok(None),
                }
            }
        };

        result.insert(var.slug.clone(), value);
    }

    validated_raw_values(tmpl, &result).map(Some)
}

/// What a script is told when variables were not given and nothing can ask:
/// each one with the flag that supplies it. Only an optional variable may be
/// given empty (`--slug=`); a required one is refused when empty, so it is
/// not offered that.
fn missing_message(tmpl: &Template, missing: &[&Variable]) -> String {
    let flag = |var: &Variable| {
        let flag = format!("--{}=<value>", var.slug);
        if var.required {
            flag
        } else {
            format!("{flag}   (--{}= for an empty value)", var.slug)
        }
    };
    let rule = format!(
        "Every variable of template '{}' must be given this way in a script.",
        tmpl.slug
    );
    match missing {
        [var] => format!(
            "no terminal to prompt on, and '{}' was not supplied.\n  \
             Pass it as a flag: {}\n  {rule}",
            var.label,
            flag(var)
        ),
        _ => {
            let width = missing
                .iter()
                .map(|var| var.label.chars().count())
                .max()
                .unwrap_or(0);
            let lines: Vec<String> = missing
                .iter()
                .map(|var| format!("    {:<width$}  {}", var.label, flag(var)))
                .collect();
            format!(
                "no terminal to prompt on, and {} variables were not supplied.\n  \
                 Pass them as flags:\n{}\n  {rule}",
                missing.len(),
                lines.join("\n")
            )
        }
    }
}
