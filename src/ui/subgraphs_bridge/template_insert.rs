use super::*;

#[derive(Default)]
struct Inserted {
    defs: Vec<SubgraphDef>,
    links: Vec<NamedLink>,
    layout: serde_json::Map<String, serde_json::Value>,
}

fn strip_copy_suffix(name: &str) -> &str {
    match name.rsplit_once(" #") {
        Some((base, n)) if !base.is_empty() && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => base,
        _ => name,
    }
}

struct TemplateEnds<'a> {
    def: &'a SubgraphDef,
    saved_as: &'a SubgraphDef,
    names: &'a [String],
    kids: &'a [SubgraphDef],
}

impl TemplateEnds<'_> {
    fn resolve(&self, n: &str, port: &str) -> Option<PlanEnd> {
        let (def, saved_as, names, kids) = (self.def, self.saved_as, self.names, self.kids);
        let translate = |channels: u32, old: &dyn Fn(&str) -> String, new: &dyn Fn(&str) -> String| {
            sg::channel_names(channels)
                .iter()
                .find(|ch| old(ch) == port)
                .map(|ch| new(ch))
                .unwrap_or_else(|| port.to_string())
        };
        match n {
            "@in" => Some(PlanEnd::new(
                def.in_int_node(),
                translate(def.inputs, &|ch| saved_as.in_int_port(ch), &|ch| def.in_int_port(ch)),
            )),
            "@out" => Some(PlanEnd::new(
                def.out_int_node(),
                translate(def.outputs, &|ch| saved_as.out_int_port(ch), &|ch| def.out_int_port(ch)),
            )),
            _ => {
                if let Some(i) = n.strip_prefix('#') {
                    return Some(PlanEnd::new(names.get(i.parse::<usize>().ok()?)?.clone(), port));
                }
                let (j, side) = n.strip_prefix('$')?.split_once('@')?;
                let kid = kids.get(j.parse::<usize>().ok()?)?;
                match side {
                    "in" => Some(PlanEnd::new(kid.in_ext_node(), port)),
                    "out" => Some(PlanEnd::new(kid.out_ext_node(), port)),
                    _ => None,
                }
            }
        }
    }

    fn named_links(&self, links: &[TemplateLink]) -> Vec<NamedLink> {
        links
            .iter()
            .filter_map(|l| {
                Some(NamedLink {
                    out: self.resolve(&l.out_node, &l.out_port)?,
                    inp: self.resolve(&l.in_node, &l.in_port)?,
                })
            })
            .collect()
    }
}

impl qobject::AppController {
    pub(super) fn insert_template(mut self: Pin<&mut Self>, tpl: SubgraphTemplate, parent: Option<String>, x: f64, y: f64) -> QString {
        let parent = parent.filter(|p| self.rust().subgraphs.find(p).is_some());
        let mut taken = self.subgraph_names(None);
        let mut built = Inserted::default();
        let root = self.as_mut().instantiate_template(tpl, parent, &mut taken, &mut built);
        built.layout.insert(format!("Subgraph:{}", root.id), serde_json::json!([x, y]));

        persist_active_plugins(self.rust().plugin_manager.as_ref());
        for def in &built.defs {
            self.as_mut().sync_subgraph_nodes(def);
        }
        let switched = built.defs.iter().any(|d| d.bypassed || d.off);
        self.as_mut().rust_mut().subgraphs.defs.extend(built.defs);
        self.persist_subgraphs();
        if switched {
            self.sync_subgraph_switches();
        }
        self.as_mut().queue_links(&built.links);
        self.as_mut().subgraphs_changed();
        QString::from(&serde_json::json!({ "subgraphId": root.id, "layout": built.layout }).to_string())
    }

    fn instantiate_template(
        mut self: Pin<&mut Self>,
        tpl: SubgraphTemplate,
        parent: Option<String>,
        taken: &mut Vec<String>,
        built: &mut Inserted,
    ) -> SubgraphDef {
        let mut def = self.subgraph_def_from_template(&tpl, parent, taken, &built.defs);
        taken.push(def.name.clone());
        let at = built.defs.len();
        built.defs.push(def.clone());

        let names =
            self.as_mut().subgraph_spawn_template_plugins(tpl.plugins, &tpl.layout, &mut def, &mut built.layout);
        built.defs[at] = def.clone();
        for (alias, key) in [("@in", format!("SubgraphIn:{}", def.id)), ("@out", format!("SubgraphOut:{}", def.id))] {
            if let Some(p) = tpl.layout.get(alias) {
                built.layout.insert(key, serde_json::json!(p));
            }
        }

        let mut kids: Vec<SubgraphDef> = Vec::new();
        for (j, child) in tpl.subgraphs.into_iter().enumerate() {
            let kid = self.as_mut().instantiate_template(child, Some(def.id.clone()), taken, built);
            if let Some(p) = tpl.layout.get(&format!("${j}")) {
                built.layout.insert(format!("Subgraph:{}", kid.id), serde_json::json!(p));
            }
            kids.push(kid);
        }

        let saved_as = SubgraphDef { as_sink: tpl.as_sink, as_source: tpl.as_source, ..def.clone() };
        let ends = TemplateEnds { def: &def, saved_as: &saved_as, names: &names, kids: &kids };
        built.links.extend(ends.named_links(&tpl.links));
        def
    }

    fn subgraph_def_from_template(
        &self,
        tpl: &SubgraphTemplate,
        parent: Option<String>,
        taken: &[String],
        pending: &[SubgraphDef],
    ) -> SubgraphDef {
        let nested = parent.is_some();
        SubgraphDef {
            id: self.fresh_subgraph_id(pending),
            name: sg::unique_name(&tpl.name, taken),
            inputs: tpl.inputs.min(sg::MAX_CHANNELS),
            outputs: tpl.outputs.min(sg::MAX_CHANNELS),
            midi_in: tpl.midi_in,
            midi_out: tpl.midi_out,
            as_sink: tpl.as_sink && !nested,
            as_source: tpl.as_source && !nested,
            members: Vec::new(),
            parent,
            bypassed: tpl.bypassed,
            off: tpl.off,
            view: serde_json::Value::Null,
        }
    }

    fn subgraph_spawn_template_plugins(
        mut self: Pin<&mut Self>,
        plugins: Vec<SavedPlugin>,
        layout: &HashMap<String, [f64; 2]>,
        def: &mut SubgraphDef,
        placed: &mut serde_json::Map<String, serde_json::Value>,
    ) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (i, mut sp) in plugins.into_iter().enumerate() {
            sp.stable_id = uuid::Uuid::new_v4().to_string();
            let base = strip_copy_suffix(&sp.display_name).to_string();
            sp.display_name = self.unique_display_name(&base);
            if let Some(p) = layout.get(&format!("#{i}")) {
                placed.insert(format!("{}:{}", sp.format, sp.display_name), serde_json::json!(p));
            }
            names.push(sp.display_name.clone());
            let (_, sid) = self.as_mut().spawn_saved_plugin(sp);
            def.members.push(sid);
        }
        names
    }
}
