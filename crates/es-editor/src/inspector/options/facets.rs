use es_anno::Editor;
use es_model::Tool;

/// Which options the inspected tool takes: the one selected shape's, else the first selected, else the armed tool's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Facets {
    pub inspected: Tool,
    pub colour: bool,
    pub stroke: bool,
    pub text: bool,
    pub strength: bool,
    pub heads: bool,
    pub dash: bool,
    pub mode: bool,
    pub selection: bool,
}

impl Facets {
    pub fn of(editor: &Editor) -> Option<Self> {
        let selected = editor.selected_ids();
        let shapes = editor.doc().shapes();
        let first = selected
            .iter()
            .find_map(|id| shapes.iter().find(|s| s.id == *id));
        let inspected = first.map_or(editor.tool(), |s| s.tool());
        let lone_text = selected.len() == 1 && inspected == Tool::Text;
        let f = Self {
            inspected,
            colour: inspected.supports_color(),
            stroke: inspected.supports_stroke_width(),
            text: lone_text || (selected.is_empty() && editor.tool() == Tool::Text),
            strength: inspected.is_redaction(),
            heads: inspected == Tool::Arrow,
            dash: inspected.uses_endpoints(),
            mode: inspected == Tool::Highlighter && editor.tool() == Tool::Highlighter,
            selection: !selected.is_empty(),
        };
        (f.colour || f.stroke || f.text || f.strength || f.selection).then_some(f)
    }
}
