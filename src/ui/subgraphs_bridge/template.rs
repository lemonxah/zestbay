use super::*;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(super) struct SubgraphTemplate {
    version: u32,
    pub(super) name: String,
    pub(super) inputs: u32,
    pub(super) outputs: u32,
    #[serde(default)]
    pub(super) midi_in: bool,
    #[serde(default)]
    pub(super) midi_out: bool,
    #[serde(default)]
    pub(super) as_sink: bool,
    #[serde(default)]
    pub(super) as_source: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) bypassed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) off: bool,
    pub(super) plugins: Vec<SavedPlugin>,
    #[serde(default)]
    pub(super) links: Vec<TemplateLink>,
    #[serde(default)]
    pub(super) layout: HashMap<String, [f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) subgraphs: Vec<SubgraphTemplate>,
}

impl SubgraphTemplate {
    pub(super) fn plugin_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.plugins.iter().map(|p| p.display_name.clone()).collect();
        for child in &self.subgraphs {
            names.extend(child.plugin_names());
        }
        names
    }

    pub(super) fn nested_count(&self) -> usize {
        self.subgraphs.iter().map(|c| 1 + c.nested_count()).sum()
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(super) struct TemplateLink {
    pub(super) out_node: String,
    pub(super) out_port: String,
    pub(super) in_node: String,
    pub(super) in_port: String,
}

fn template_layout(
    saved: &HashMap<String, Vec<f64>>,
    def: &SubgraphDef,
    plugins: &[SavedPlugin],
    children: &[SubgraphDef],
) -> HashMap<String, [f64; 2]> {
    let mut layout = HashMap::new();
    let mut put = |key: String, alias: String| {
        if let Some(p) = saved.get(&key).filter(|p| p.len() >= 2) {
            layout.insert(alias, [p[0], p[1]]);
        }
    };
    for (i, p) in plugins.iter().enumerate() {
        put(format!("{}:{}", p.format, p.display_name), format!("#{i}"));
    }
    put(format!("SubgraphIn:{}", def.id), "@in".into());
    put(format!("SubgraphOut:{}", def.id), "@out".into());
    for (j, child) in children.iter().enumerate() {
        put(format!("Subgraph:{}", child.id), format!("${j}"));
    }
    layout
}

impl qobject::AppController {
    fn saved_plugin_for(&self, stable_id: &str) -> Option<SavedPlugin> {
        let info = self.rust().plugin_manager.as_ref()?.find_by_stable_id(stable_id)?;
        Some(SavedPlugin::from(info))
    }

    pub(super) fn build_template(&self, def: &SubgraphDef, name: &str) -> Option<SubgraphTemplate> {
        let graph = self.rust().graph.clone()?;
        let saved: HashMap<String, Vec<f64>> =
            serde_json::from_str(&read_config_json_text("layout.json", "{}")).unwrap_or_default();
        let nodes = graph.get_all_nodes();
        Some(self.template_of(&graph, &nodes, &saved, def, name))
    }

    fn template_of(
        &self,
        graph: &GraphState,
        nodes: &[Node],
        saved: &HashMap<String, Vec<f64>>,
        def: &SubgraphDef,
        name: &str,
    ) -> SubgraphTemplate {
        let plugins: Vec<SavedPlugin> = def.members.iter().filter_map(|m| self.saved_plugin_for(m)).collect();
        let children: Vec<SubgraphDef> =
            self.rust().subgraphs.children(Some(&def.id)).into_iter().cloned().collect();
        let links = self.subgraph_template_links(graph, nodes, def, &plugins, &children);
        let layout = template_layout(saved, def, &plugins, &children);

        SubgraphTemplate {
            version: 1,
            name: name.to_string(),
            inputs: def.inputs,
            outputs: def.outputs,
            midi_in: def.midi_in,
            midi_out: def.midi_out,
            as_sink: def.as_sink,
            as_source: def.as_source,
            bypassed: def.bypassed,
            off: def.off,
            plugins,
            links,
            layout,
            subgraphs: children
                .iter()
                .map(|child| self.template_of(graph, nodes, saved, child, &child.name))
                .collect(),
        }
    }

    fn subgraph_template_links(
        &self,
        graph: &GraphState,
        nodes: &[Node],
        def: &SubgraphDef,
        plugins: &[SavedPlugin],
        children: &[SubgraphDef],
    ) -> Vec<TemplateLink> {
        let mut from: HashMap<String, String> = HashMap::new();
        let mut to: HashMap<String, String> = HashMap::new();
        for (i, p) in plugins.iter().enumerate() {
            from.insert(p.display_name.clone(), format!("#{i}"));
            to.insert(p.display_name.clone(), format!("#{i}"));
        }
        from.insert(def.in_int_node(), "@in".into());
        to.insert(def.out_int_node(), "@out".into());

        let members = self.member_nodes();
        let e = Subgraphs::edges(nodes, &def.id);
        let mut touch: Vec<u32> = def.members.iter().filter_map(|m| members.get(m).copied()).collect();
        touch.extend([e.in_int, e.out_int].into_iter().flatten());
        for (j, child) in children.iter().enumerate() {
            to.insert(child.in_ext_node(), format!("${j}@in"));
            from.insert(child.out_ext_node(), format!("${j}@out"));
            let ce = Subgraphs::edges(nodes, &child.id);
            touch.extend([ce.in_ext, ce.out_ext].into_iter().flatten());
        }
        let mut links: Vec<TemplateLink> = Vec::new();
        for (_, l) in sgui::named_links_touching(graph, &touch) {
            if let (Some(o), Some(i)) = (from.get(&l.out.node), to.get(&l.inp.node)) {
                links.push(TemplateLink {
                    out_node: o.clone(),
                    out_port: l.out.port,
                    in_node: i.clone(),
                    in_port: l.inp.port,
                });
            }
        }
        links
    }
}
