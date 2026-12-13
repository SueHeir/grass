//! Schedule text and Graphviz DOT output helpers.

use crate::{Scheduler, StoredPhase, StoredSystemEntry, SystemGroupInfo};
use std::collections::HashMap;

struct PhaseGroup<'a> {
    sort_key: (u32, u32),
    name: &'a str,
    entries: Vec<(usize, &'a StoredSystemEntry)>,
}

fn sanitize_dot_id(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn group_by_phase<'a>(
    systems: &'a [(StoredSystemEntry, StoredPhase)],
    mut include: impl FnMut(&StoredSystemEntry) -> bool,
) -> Vec<PhaseGroup<'a>> {
    let mut groups: Vec<PhaseGroup<'a>> = Vec::new();
    for (i, (entry, phase)) in systems.iter().enumerate() {
        if !include(entry) {
            continue;
        }
        let sort_key = phase.sort_key();
        let name = phase.phase_name();
        if let Some(last) = groups.last_mut() {
            if last.sort_key == sort_key && last.name == name {
                last.entries.push((i, entry));
                continue;
            }
        }
        groups.push(PhaseGroup {
            sort_key,
            name,
            entries: vec![(i, entry)],
        });
    }
    groups
}

impl Scheduler {
    fn short_name(full: &str) -> String {
        let parts: Vec<&str> = full.rsplitn(3, "::").collect();
        match parts.len() {
            0 => full.to_string(),
            1 => parts[0].to_string(),
            _ => format!("{}::{}", parts[1], parts[0]),
        }
    }

    fn condition_short_name(full: &str) -> String {
        if full.contains("in_state") && full.contains("{{closure}}") {
            return "in_state(..)".to_string();
        }
        if full.contains("first_stage_only") && full.contains("{{closure}}") {
            return "first_stage_only()".to_string();
        }
        if full.contains("in_stage") && full.contains("{{closure}}") {
            return "in_stage(..)".to_string();
        }
        if full.contains("{{closure}}") {
            if let Some(pos) = full.rfind("::{{closure}}") {
                let prefix = &full[..pos];
                if let Some(last_sep) = prefix.rfind("::") {
                    return format!("{}(..)", &prefix[last_sep + 2..]);
                }
                return format!("{}(..)", prefix);
            }
        }
        Self::short_name(full)
    }

    /// Prints the organized setup and update schedules to stdout, grouped by phase.
    pub fn print_schedule(&self) {
        println!("\n═══ Setup Systems ═══");
        let mut last_key: Option<(u32, u32)> = None;
        for (entry, phase) in &self.setup_systems {
            if last_key != Some(phase.sort_key()) {
                println!("  [{}]", phase.phase_name());
                last_key = Some(phase.sort_key());
            }
            let short = Self::short_name(&entry.name);
            if let Some(lbl) = &entry.label {
                print!("    {}  [{}]", short, lbl);
            } else {
                print!("    {}", short);
            }
            if !entry.afters.is_empty() {
                print!("  after: {}", entry.afters.join(", "));
            }
            if !entry.befores.is_empty() {
                print!("  before: {}", entry.befores.join(", "));
            }
            if let Some(cond) = &entry.condition_name {
                print!("  run_if: {}", Self::condition_short_name(cond));
            }
            println!();
        }

        println!("\n═══ Update Systems (per-step) ═══");
        let mut last_key: Option<(u32, u32)> = None;
        for (entry, phase) in &self.update_systems {
            if last_key != Some(phase.sort_key()) {
                println!("  [{}]", phase.phase_name());
                last_key = Some(phase.sort_key());
            }
            let short = Self::short_name(&entry.name);
            if let Some(lbl) = &entry.label {
                print!("    {}  [{}]", short, lbl);
            } else {
                print!("    {}", short);
            }
            if !entry.afters.is_empty() {
                print!("  after: {}", entry.afters.join(", "));
            }
            if !entry.befores.is_empty() {
                print!("  before: {}", entry.befores.join(", "));
            }
            if let Some(cond) = &entry.condition_name {
                print!("  run_if: {}", Self::condition_short_name(cond));
            }
            println!();
        }
        println!();
    }

    fn condition_stage_index(&self, cond_name: &str) -> Option<usize> {
        Self::condition_stage_index_static(cond_name, &self.stage_names)
    }

    fn condition_stage_index_static(cond_name: &str, stage_names: &[String]) -> Option<usize> {
        if stage_names.is_empty() {
            return None;
        }
        if let Some(variant) = cond_name
            .strip_prefix("in_state(")
            .or_else(|| cond_name.strip_prefix("on_enter_state("))
            .and_then(|s| s.strip_suffix(')'))
        {
            let variant_lower = variant.to_lowercase();
            return stage_names
                .iter()
                .position(|s| s.to_lowercase() == variant_lower);
        }
        if let Some(name) = cond_name
            .strip_prefix("in_stage(")
            .or_else(|| cond_name.strip_prefix("on_enter_stage("))
            .and_then(|s| s.strip_suffix(')'))
        {
            return stage_names.iter().position(|s| s == name);
        }
        if cond_name == "first_stage_only()" {
            return Some(0);
        }
        None
    }

    fn system_visible_in_stage(&self, entry: &StoredSystemEntry, stage_idx: usize) -> bool {
        match &entry.condition_name {
            None => true,
            Some(cond) => match self.condition_stage_index(cond) {
                Some(idx) => idx == stage_idx,
                None => true,
            },
        }
    }

    fn setup_visible_in_stage(&self, entry: &StoredSystemEntry, stage_idx: usize) -> bool {
        self.system_visible_in_stage(entry, stage_idx)
    }

    /// Writes the organized schedule to `path` as a Graphviz DOT file.
    pub fn write_dot(&self, path: &str) {
        use std::io::Write;
        let out = self.render_dot();
        let mut file = std::fs::File::create(path).expect("Failed to create DOT file");
        file.write_all(out.as_bytes())
            .expect("Failed to write DOT file");
        println!("Schedule DOT file written to: {}", path);
    }

    fn render_dot(&self) -> String {
        let mut out = String::new();
        out.push_str("digraph schedule {\n");
        out.push_str("    node [shape=box, style=filled, fillcolor=lightyellow];\n\n");

        let node_id = |prefix: &str, idx: usize| -> String { format!("{}_{}", prefix, idx) };
        let stage_names = &self.stage_names;

        // Whole-stage conditions (in_state/in_stage/first_stage_only) are redundant inside their
        // matching stage cluster, whereas one-shot on_enter_* conditions remain conditional there.
        let cond_redundant_in_stage = |cond: &str, si: usize| -> bool {
            !cond.starts_with("on_enter_")
                && Self::condition_stage_index_static(cond, stage_names) == Some(si)
        };

        let make_label = |entry: &StoredSystemEntry, current_stage: Option<usize>| -> String {
            let short = Self::short_name(&entry.name);
            let mut label = if let Some(lbl) = &entry.label {
                format!("{}\\n[{}]", short, lbl)
            } else {
                short
            };
            if let Some(cond) = &entry.condition_name {
                let show_cond = match current_stage {
                    Some(si) => !cond_redundant_in_stage(cond, si),
                    None => true,
                };
                if show_cond {
                    label.push_str(&format!("\\nrun_if: {}", Self::condition_short_name(cond)));
                }
            }
            label
        };

        let node_style = |entry: &StoredSystemEntry, current_stage: Option<usize>| -> String {
            let is_conditional = match &entry.condition_name {
                Some(cond) => match current_stage {
                    Some(si) => !cond_redundant_in_stage(cond, si),
                    None => true,
                },
                None => false,
            };
            if is_conditional {
                "style=\"filled,dashed\"".to_string()
            } else {
                "style=filled".to_string()
            }
        };

        if self.stage_names.is_empty() {
            out.insert_str("digraph schedule {\n".len(), "    rankdir=TB;\n");
            let setup_groups = group_by_phase(&self.setup_systems, |_| true);
            self.write_dot_flat(&mut out, &node_id, &make_label, &node_style, &setup_groups);
        } else {
            out.insert_str(
                "digraph schedule {\n".len(),
                "    rankdir=TB;\n    newrank=true;\n",
            );
            self.write_dot_per_stage(&mut out, &node_id, &make_label, &node_style);
        }

        out.push_str("    subgraph cluster_legend {\n");
        out.push_str("        label=\"Legend\";\n");
        out.push_str("        style=filled; fillcolor=white;\n");
        out.push_str("        node [shape=plaintext, style=\"\", fillcolor=white];\n");
        out.push_str("        legend_1 [label=\"Blue bold = execution order\"];\n");
        out.push_str("        legend_2 [label=\"Red dashed = before/after constraint\"];\n");
        out.push_str("        legend_3 [label=\"Purple dotted = requires constraint\"];\n");
        out.push_str("        legend_4 [label=\"Green bold = run loop\"];\n");
        out.push_str("        legend_5 [label=\"Dashed border = conditional (run_if)\"];\n");
        out.push_str(
            "        legend_1 -> legend_2 -> legend_3 -> legend_4 -> legend_5 [style=invis];\n",
        );
        out.push_str("    }\n\n");

        out.push_str("}\n");
        out
    }

    fn emit_group_subgraph(
        out: &mut String,
        info: &SystemGroupInfo,
        entry: &StoredSystemEntry,
        idx: usize,
        prefix: &str,
        indent: &str,
    ) {
        let gprefix = format!("{}_{}_g", prefix, idx);
        let mut glabel = entry.name.clone();
        if let Some(cond) = &info.loop_condition_name {
            let max = info.max_iterations.unwrap_or(0);
            glabel.push_str(&format!(
                "\\nloop while {} (max {})",
                Self::short_name(cond),
                max
            ));
        }

        out.push_str(&format!(
            "{}subgraph cluster_group_{}_{} {{\n",
            indent, prefix, idx
        ));
        out.push_str(&format!("{}    label=\"{}\";\n", indent, glabel));
        out.push_str(&format!(
            "{}    style=filled; fillcolor=\"#E0F7FA\";\n",
            indent
        ));

        let mut phase_groups: Vec<(&str, Vec<usize>)> = Vec::new();
        for (j, (_sys_name, phase_name)) in info.inner_systems.iter().enumerate() {
            if let Some(last) = phase_groups.last_mut() {
                if last.0 == phase_name.as_str() {
                    last.1.push(j);
                    continue;
                }
            }
            phase_groups.push((phase_name.as_str(), vec![j]));
        }

        for (pg_idx, (phase_name, indices)) in phase_groups.iter().enumerate() {
            out.push_str(&format!(
                "{}    subgraph cluster_group_{}_{}_{}_{} {{\n",
                indent,
                prefix,
                idx,
                pg_idx,
                sanitize_dot_id(phase_name)
            ));
            out.push_str(&format!("{}        label=\"{}\";\n", indent, phase_name));
            out.push_str(&format!(
                "{}        style=filled; fillcolor=lightyellow;\n",
                indent
            ));
            for &j in indices {
                let short = Self::short_name(&info.inner_systems[j].0);
                out.push_str(&format!(
                    "{}        {}{} [label=\"{}\", style=filled, fillcolor=lightyellow];\n",
                    indent, gprefix, j, short
                ));
            }
            out.push_str(&format!("{}    }}\n", indent));
        }

        for j in 0..info.inner_systems.len().saturating_sub(1) {
            out.push_str(&format!(
                "{}    {}{} -> {}{} [color=blue, style=bold];\n",
                indent,
                gprefix,
                j,
                gprefix,
                j + 1
            ));
        }

        if info.loop_condition_name.is_some() && !info.inner_systems.is_empty() {
            let last_j = info.inner_systems.len() - 1;
            let cond_short = info
                .loop_condition_name
                .as_ref()
                .map(|c| Self::short_name(c))
                .unwrap_or_default();
            out.push_str(&format!(
                "{}    {}{} -> {}0 [color=green, style=bold, label=\"loop while {}\"];\n",
                indent, gprefix, last_j, gprefix, cond_short
            ));
        }

        out.push_str(&format!("{}}}\n", indent));
    }

    fn write_dot_flat(
        &self,
        out: &mut String,
        node_id: &dyn Fn(&str, usize) -> String,
        make_label: &dyn Fn(&StoredSystemEntry, Option<usize>) -> String,
        node_style: &dyn Fn(&StoredSystemEntry, Option<usize>) -> String,
        setup_groups: &[PhaseGroup<'_>],
    ) {
        for (g, group) in setup_groups.iter().enumerate() {
            let ns = group.sort_key.0;
            out.push_str(&format!(
                "    subgraph cluster_setup_ns{}_{}_{} {{\n",
                ns,
                g,
                sanitize_dot_id(group.name)
            ));
            out.push_str(&format!("        label=\"Setup: {}\";\n", group.name));
            out.push_str("        style=filled; fillcolor=lightblue;\n");
            for &(i, entry) in &group.entries {
                out.push_str(&format!(
                    "        {} [label=\"{}\", {}];\n",
                    node_id("setup", i),
                    make_label(entry, None),
                    node_style(entry, None)
                ));
            }
            out.push_str("    }\n\n");
        }
        for i in 0..setup_groups.len().saturating_sub(1) {
            let tail = node_id("setup", setup_groups[i].entries.last().unwrap().0);
            let head = node_id("setup", setup_groups[i + 1].entries.first().unwrap().0);
            out.push_str(&format!(
                "    {} -> {} [color=blue, style=bold];\n",
                tail, head
            ));
        }
        for group in setup_groups {
            for w in group.entries.windows(2) {
                out.push_str(&format!(
                    "    {} -> {} [color=blue, style=bold];\n",
                    node_id("setup", w[0].0),
                    node_id("setup", w[1].0)
                ));
            }
        }

        let update_groups = group_by_phase(&self.update_systems, |_| true);
        let mut first_id: HashMap<usize, String> = HashMap::new();
        let mut last_id: HashMap<usize, String> = HashMap::new();

        for (g, group) in update_groups.iter().enumerate() {
            let ns = group.sort_key.0;
            out.push_str(&format!(
                "    subgraph cluster_ns{}_{}_{} {{\n",
                ns,
                g,
                sanitize_dot_id(group.name)
            ));
            out.push_str(&format!("        label=\"{}\";\n", group.name));
            out.push_str("        style=filled; fillcolor=lightyellow;\n");
            for &(i, entry) in &group.entries {
                if let Some(info) = entry.system.group_info() {
                    Self::emit_group_subgraph(out, info, entry, i, "update", "        ");
                    if !info.inner_systems.is_empty() {
                        first_id.insert(i, format!("update_{}_g0", i));
                        last_id
                            .insert(i, format!("update_{}_g{}", i, info.inner_systems.len() - 1));
                    } else {
                        let nid = node_id("update", i);
                        first_id.insert(i, nid.clone());
                        last_id.insert(i, nid);
                    }
                } else {
                    let nid = node_id("update", i);
                    out.push_str(&format!(
                        "        {} [label=\"{}\", {}];\n",
                        nid,
                        make_label(entry, None),
                        node_style(entry, None)
                    ));
                    first_id.insert(i, nid.clone());
                    last_id.insert(i, nid);
                }
            }
            out.push_str("    }\n\n");
        }

        for group in &update_groups {
            for w in group.entries.windows(2) {
                out.push_str(&format!(
                    "    {} -> {} [color=blue, style=bold];\n",
                    last_id[&w[0].0], first_id[&w[1].0]
                ));
            }
        }

        let mut label_to_first: HashMap<String, String> = HashMap::new();
        for (i, (entry, _)) in self.update_systems.iter().enumerate() {
            if let Some(lbl) = &entry.label {
                label_to_first.insert(lbl.clone(), first_id[&i].clone());
            }
        }
        for (i, (entry, _)) in self.update_systems.iter().enumerate() {
            let from = &first_id[&i];
            for b in &entry.befores {
                if let Some(target) = label_to_first.get(b) {
                    out.push_str(&format!(
                        "    {} -> {} [color=red, style=dashed, label=\"before\"];\n",
                        from, target
                    ));
                }
            }
            for a in &entry.afters {
                if let Some(source) = label_to_first.get(a) {
                    out.push_str(&format!(
                        "    {} -> {} [color=red, style=dashed, label=\"after\"];\n",
                        source, from
                    ));
                }
            }
        }
        for (i, (entry, _)) in self.update_systems.iter().enumerate() {
            let from = &first_id[&i];
            for req in &entry.requires {
                if let Some(target) = label_to_first.get(req) {
                    out.push_str(&format!(
                        "    {} -> {} [color=purple, style=dotted, label=\"requires\", constraint=false];\n",
                        from, target
                    ));
                }
            }
        }

        let tails: Vec<&String> = update_groups
            .iter()
            .map(|g| &last_id[&g.entries.last().unwrap().0])
            .collect();
        let heads: Vec<&String> = update_groups
            .iter()
            .map(|g| &first_id[&g.entries.first().unwrap().0])
            .collect();
        for i in 0..tails.len().saturating_sub(1) {
            out.push_str(&format!(
                "    {} -> {} [color=blue, style=bold];\n",
                tails[i],
                heads[i + 1]
            ));
        }
        if self.update_systems.len() >= 2 {
            if let (Some(tail), Some(head)) = (tails.last(), heads.first()) {
                out.push_str(&format!(
                    "    {} -> {} [color=green, style=bold, label=\"run loop\", constraint=false];\n",
                    tail, head
                ));
            }
        }
        if !setup_groups.is_empty() && !heads.is_empty() {
            let last_setup = setup_groups.last().unwrap();
            let last_setup_node = node_id("setup", last_setup.entries.last().unwrap().0);
            out.push_str(&format!(
                "    {} -> {} [color=blue, style=bold, label=\"start run\"];\n",
                last_setup_node, heads[0]
            ));
        }
    }

    fn write_dot_per_stage(
        &self,
        out: &mut String,
        node_id: &dyn Fn(&str, usize) -> String,
        make_label: &dyn Fn(&StoredSystemEntry, Option<usize>) -> String,
        node_style: &dyn Fn(&StoredSystemEntry, Option<usize>) -> String,
    ) {
        let stage_colors = [
            "#E8F5E9", "#E3F2FD", "#FFF3E0", "#F3E5F5", "#FFFDE7", "#FCE4EC",
        ];

        let mut stage_first_nodes: Vec<String> = Vec::new();

        for (si, stage_name) in self.stage_names.iter().enumerate() {
            let prefix = format!("s{}", si);
            let fill = stage_colors[si % stage_colors.len()];

            out.push_str(&format!("    subgraph cluster_stage_{} {{\n", si));
            out.push_str(&format!("        label=\"Stage: {}\";\n", stage_name));
            out.push_str(&format!("        style=filled; fillcolor=\"{}\";\n", fill));
            out.push_str("        color=darkgreen; penwidth=2;\n");

            let stage_setup_groups =
                group_by_phase(&self.setup_systems, |e| self.setup_visible_in_stage(e, si));

            for (g, group) in stage_setup_groups.iter().enumerate() {
                let setup_prefix = format!("{}setup", prefix);
                let ns = group.sort_key.0;
                out.push_str(&format!(
                    "        subgraph cluster_s{}_setup_ns{}_{}_{} {{\n",
                    si,
                    ns,
                    g,
                    sanitize_dot_id(group.name)
                ));
                out.push_str(&format!("            label=\"Setup: {}\";\n", group.name));
                out.push_str("            style=filled; fillcolor=lightblue;\n");
                for &(i, entry) in &group.entries {
                    out.push_str(&format!(
                        "            {} [label=\"{}\", {}];\n",
                        node_id(&setup_prefix, i),
                        make_label(entry, Some(si)),
                        node_style(entry, Some(si))
                    ));
                }
                out.push_str("        }\n");
            }

            let stage_groups = group_by_phase(&self.update_systems, |e| {
                self.system_visible_in_stage(e, si)
            });

            let mut stage_first_id: HashMap<usize, String> = HashMap::new();
            let mut stage_last_id: HashMap<usize, String> = HashMap::new();

            for (g, group) in stage_groups.iter().enumerate() {
                let ns = group.sort_key.0;
                out.push_str(&format!(
                    "        subgraph cluster_s{}_ns{}_{}_{} {{\n",
                    si,
                    ns,
                    g,
                    sanitize_dot_id(group.name)
                ));
                out.push_str(&format!("            label=\"{}\";\n", group.name));
                out.push_str("            style=filled; fillcolor=lightyellow;\n");
                for &(i, entry) in &group.entries {
                    if let Some(info) = entry.system.group_info() {
                        Self::emit_group_subgraph(out, info, entry, i, &prefix, "            ");
                        if !info.inner_systems.is_empty() {
                            stage_first_id.insert(i, format!("{}_{}_g0", prefix, i));
                            stage_last_id.insert(
                                i,
                                format!("{}_{}_g{}", prefix, i, info.inner_systems.len() - 1),
                            );
                        } else {
                            let nid = node_id(&prefix, i);
                            stage_first_id.insert(i, nid.clone());
                            stage_last_id.insert(i, nid);
                        }
                    } else {
                        let nid = node_id(&prefix, i);
                        out.push_str(&format!(
                            "            {} [label=\"{}\", {}];\n",
                            nid,
                            make_label(entry, Some(si)),
                            node_style(entry, Some(si))
                        ));
                        stage_first_id.insert(i, nid.clone());
                        stage_last_id.insert(i, nid);
                    }
                }
                out.push_str("        }\n");
            }

            out.push_str("    }\n\n");

            let setup_prefix = format!("{}setup", prefix);
            let first_node_id = if let Some(first_sg) = stage_setup_groups.first() {
                node_id(&setup_prefix, first_sg.entries.first().unwrap().0)
            } else if let Some(first_ug) = stage_groups.first() {
                stage_first_id[&first_ug.entries.first().unwrap().0].clone()
            } else {
                continue;
            };
            stage_first_nodes.push(first_node_id);

            for group in &stage_setup_groups {
                for w in group.entries.windows(2) {
                    out.push_str(&format!(
                        "    {} -> {} [color=blue, style=bold];\n",
                        node_id(&setup_prefix, w[0].0),
                        node_id(&setup_prefix, w[1].0)
                    ));
                }
            }
            for g in 0..stage_setup_groups.len().saturating_sub(1) {
                let tail = node_id(
                    &setup_prefix,
                    stage_setup_groups[g].entries.last().unwrap().0,
                );
                let head = node_id(
                    &setup_prefix,
                    stage_setup_groups[g + 1].entries.first().unwrap().0,
                );
                out.push_str(&format!(
                    "    {} -> {} [color=blue, style=bold];\n",
                    tail, head
                ));
            }

            if let (Some(last_sg), Some(first_ug)) =
                (stage_setup_groups.last(), stage_groups.first())
            {
                let tail = node_id(&setup_prefix, last_sg.entries.last().unwrap().0);
                let head = &stage_first_id[&first_ug.entries.first().unwrap().0];
                out.push_str(&format!(
                    "    {} -> {} [color=blue, style=bold, label=\"start run\"];\n",
                    tail, head
                ));
            }

            for group in &stage_groups {
                for w in group.entries.windows(2) {
                    out.push_str(&format!(
                        "    {} -> {} [color=blue, style=bold];\n",
                        stage_last_id[&w[0].0], stage_first_id[&w[1].0]
                    ));
                }
            }
            for g in 0..stage_groups.len().saturating_sub(1) {
                let tail = &stage_last_id[&stage_groups[g].entries.last().unwrap().0];
                let head = &stage_first_id[&stage_groups[g + 1].entries.first().unwrap().0];
                out.push_str(&format!(
                    "    {} -> {} [color=blue, style=bold];\n",
                    tail, head
                ));
            }

            let mut label_to_node: HashMap<String, String> = HashMap::new();
            for (i, (entry, _)) in self.update_systems.iter().enumerate() {
                if !self.system_visible_in_stage(entry, si) {
                    continue;
                }
                if let Some(lbl) = &entry.label {
                    label_to_node.insert(
                        lbl.clone(),
                        stage_first_id
                            .get(&i)
                            .cloned()
                            .unwrap_or_else(|| node_id(&prefix, i)),
                    );
                }
            }
            for (i, (entry, _)) in self.update_systems.iter().enumerate() {
                if !self.system_visible_in_stage(entry, si) {
                    continue;
                }
                let from = stage_first_id
                    .get(&i)
                    .cloned()
                    .unwrap_or_else(|| node_id(&prefix, i));
                for b in &entry.befores {
                    if let Some(target) = label_to_node.get(b) {
                        out.push_str(&format!(
                            "    {} -> {} [color=red, style=dashed, label=\"before\"];\n",
                            from, target
                        ));
                    }
                }
                for a in &entry.afters {
                    if let Some(source) = label_to_node.get(a) {
                        out.push_str(&format!(
                            "    {} -> {} [color=red, style=dashed, label=\"after\"];\n",
                            source, from
                        ));
                    }
                }
            }
            for (i, (entry, _)) in self.update_systems.iter().enumerate() {
                if !self.system_visible_in_stage(entry, si) {
                    continue;
                }
                let from = stage_first_id
                    .get(&i)
                    .cloned()
                    .unwrap_or_else(|| node_id(&prefix, i));
                for req in &entry.requires {
                    if let Some(target) = label_to_node.get(req) {
                        out.push_str(&format!(
                            "    {} -> {} [color=purple, style=dotted, label=\"requires\", constraint=false];\n",
                            from, target
                        ));
                    }
                }
            }

            if let (Some(first_ug), Some(last_ug)) = (stage_groups.first(), stage_groups.last()) {
                let first_run = &stage_first_id[&first_ug.entries.first().unwrap().0];
                let last_run = &stage_last_id[&last_ug.entries.last().unwrap().0];

                if stage_groups.len() >= 2 || first_ug.entries.len() >= 2 {
                    out.push_str(&format!(
                        "    {} -> {} [color=green, style=bold, label=\"run loop\", constraint=false];\n",
                        last_run, first_run
                    ));
                }
            }
        }

        for si in 0..self.stage_names.len().saturating_sub(1) {
            let this_prefix = format!("s{}", si);
            let next_prefix = format!("s{}", si + 1);
            let next_setup_prefix = format!("{}setup", next_prefix);

            let last_node = self
                .update_systems
                .iter()
                .enumerate()
                .rev()
                .find(|(_, (entry, _))| self.system_visible_in_stage(entry, si))
                .map(|(i, (entry, _))| {
                    if let Some(info) = entry.system.group_info() {
                        if !info.inner_systems.is_empty() {
                            return format!(
                                "{}_{}_g{}",
                                this_prefix,
                                i,
                                info.inner_systems.len() - 1
                            );
                        }
                    }
                    node_id(&this_prefix, i)
                });

            let first_node = self
                .setup_systems
                .iter()
                .enumerate()
                .find(|(_, (entry, _))| self.setup_visible_in_stage(entry, si + 1))
                .map(|(i, _)| node_id(&next_setup_prefix, i))
                .or_else(|| {
                    self.update_systems
                        .iter()
                        .enumerate()
                        .find(|(_, (entry, _))| self.system_visible_in_stage(entry, si + 1))
                        .map(|(i, (entry, _))| {
                            if let Some(info) = entry.system.group_info() {
                                if !info.inner_systems.is_empty() {
                                    return format!("{}_{}_g0", next_prefix, i);
                                }
                            }
                            node_id(&next_prefix, i)
                        })
                });

            if let (Some(from), Some(to)) = (last_node, first_node) {
                out.push_str(&format!(
                    "    {} -> {} [color=darkgreen, style=bold, penwidth=3, label=\"next stage\", constraint=false];\n",
                    from, to
                ));
            }
        }

        if stage_first_nodes.len() >= 2 {
            out.push_str(&format!(
                "    {{ rank=same; {} }}\n\n",
                stage_first_nodes.join("; ")
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{on_enter_stage, on_enter_state, CurrentState, ScheduleSet, SystemExt};

    #[derive(Clone, Copy, Debug)]
    enum WeirdPhase {
        PostForce,
    }
    impl ScheduleSet for WeirdPhase {
        fn to_index(&self) -> u32 {
            0
        }
        fn name(&self) -> &'static str {
            "Post-Force :: Step 1"
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum SolverA {
        Force,
    }
    impl ScheduleSet for SolverA {
        fn to_index(&self) -> u32 {
            0
        }
        fn name(&self) -> &'static str {
            "Force"
        }
    }

    #[derive(Clone, Copy, Debug)]
    enum SolverB {
        Force,
    }
    impl ScheduleSet for SolverB {
        fn to_index(&self) -> u32 {
            0
        }
        fn name(&self) -> &'static str {
            "Force"
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum SimPhase {
        Fill,
        Drain,
    }

    fn sys_a() {}
    fn sys_b() {}
    fn on_drain_state() {}
    fn on_drain_stage() {}

    #[test]
    fn dot_sanitizes_cluster_ids() {
        let mut s = Scheduler::default();
        s.add_update_system(sys_a, WeirdPhase::PostForce);
        s.organize_systems();
        let dot = s.render_dot();
        assert!(dot.contains("subgraph cluster_ns0_0_Post_Force____Step_1 {"));
        assert!(dot.contains("label=\"Post-Force :: Step 1\";"));
    }

    #[test]
    fn dot_disambiguates_same_phase_name_across_namespaces() {
        let mut s = Scheduler::default();
        s.set_schedule_namespace::<SolverA>(0);
        s.set_schedule_namespace::<SolverB>(1);
        s.add_update_system(sys_a, SolverA::Force);
        s.add_update_system(sys_b, SolverB::Force);
        s.organize_systems();
        let dot = s.render_dot();
        assert!(dot.contains("subgraph cluster_ns0_0_Force {"));
        assert!(dot.contains("subgraph cluster_ns1_1_Force {"));
    }

    #[test]
    fn on_enter_state_and_stage_only_appear_in_matching_stage() {
        let mut s = Scheduler::default();
        s.add_scheduler_manager();
        s.add_resource(CurrentState(SimPhase::Fill));
        s.set_stage_names(&["fill", "drain"]);
        s.add_update_system(
            on_drain_state.run_if(on_enter_state(SimPhase::Drain)),
            SolverA::Force,
        );
        s.add_update_system(
            on_drain_stage.run_if(on_enter_stage("drain")),
            SolverA::Force,
        );
        s.organize_systems();

        let dot = s.render_dot();
        let stage0_start = dot.find("subgraph cluster_stage_0").unwrap();
        let stage1_start = dot.find("subgraph cluster_stage_1").unwrap();
        let stage0_block = &dot[stage0_start..stage1_start];
        let stage1_block = &dot[stage1_start..];

        assert!(!stage0_block.contains("on_drain_state"));
        assert!(!stage0_block.contains("on_drain_stage"));
        assert!(stage1_block.contains("on_drain_state"));
        assert!(stage1_block.contains("on_drain_stage"));
        assert!(stage1_block.contains("run_if: on_enter_state(Drain)"));
        assert!(stage1_block.contains("run_if: on_enter_stage(drain)"));
    }
}

#[cfg(test)]
mod fleet_regression {
    use crate::{ScheduleSet, Scheduler};

    #[derive(Clone, Copy, Debug)]
    struct Phase;

    impl ScheduleSet for Phase {
        fn to_index(&self) -> u32 {
            0
        }

        fn name(&self) -> &'static str {
            "Update"
        }
    }

    fn first() {}
    fn second() {}

    #[test]
    fn flat_single_phase_closes_loop_from_second_to_first() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system(first, Phase);
        scheduler.add_update_system(second, Phase);
        scheduler.organize_systems();

        let dot = scheduler.render_dot();
        assert!(dot.contains("update_0 -> update_1 "));
        let loops: Vec<_> = dot
            .lines()
            .filter(|l| l.contains("label=\"run loop\""))
            .collect();
        assert_eq!(loops.len(), 1);
        assert!(loops[0].trim_start().starts_with("update_1 -> update_0 "));
    }

    #[test]
    fn flat_single_system_has_no_self_loop() {
        let mut scheduler = Scheduler::default();
        scheduler.add_update_system(first, Phase);
        scheduler.organize_systems();

        let dot = scheduler.render_dot();
        assert!(dot.contains("update_0 ["));
        assert!(!dot.contains("update_0 -> update_0 "));
    }

    #[test]
    fn flat_setup_only_has_no_update_edges() {
        let mut scheduler = Scheduler::default();
        scheduler.add_setup_system(first, Phase);
        scheduler.add_setup_system(second, Phase);
        scheduler.organize_systems();

        let dot = scheduler.render_dot();
        assert!(dot.contains("setup_0 -> setup_1 "));
        assert!(!dot.contains("label=\"start run\""));
        assert!(!dot.contains("label=\"run loop\""));
    }

    #[test]
    fn flat_one_group_with_two_inner_systems_has_no_outer_loop() {
        let mut scheduler = Scheduler::default();
        let group = crate::SystemGroup::new("pair")
            .add_system(first, Phase)
            .add_system(second, Phase);
        scheduler.add_update_system(group, Phase);
        scheduler.organize_systems();

        let dot = scheduler.render_dot();
        assert!(dot.contains("update_0_g0 -> update_0_g1 "));
        assert!(!dot.contains("label=\"run loop\""));
    }
}
