use super::doc::{DocEvent, DocModel};
use es_app::drawing_style;
use es_store::Paths;
use gpui::{AppContext, Context, Entity, Subscription};

pub use drawing_style::{DELAY, saved};

pub struct StyleStore {
    doc: Entity<DocModel>,
    store: Entity<drawing_style::StyleStore>,
    _on_tool: Subscription,
}

impl StyleStore {
    pub fn new(doc: Entity<DocModel>, paths: Option<Paths>, cx: &mut Context<Self>) -> Self {
        let on_tool = cx.subscribe(&doc, |this, _, event: &DocEvent, cx| {
            if *event == DocEvent::ToolChanged {
                this.changed(cx);
            }
        });
        Self {
            doc,
            store: cx.new(|_| drawing_style::StyleStore::new(paths)),
            _on_tool: on_tool,
        }
    }

    pub fn changed(&mut self, cx: &mut Context<Self>) {
        let preset = self.doc.read(cx).editor().preset();
        self.store.update(cx, |s, cx| s.changed(preset, cx));
    }
}
