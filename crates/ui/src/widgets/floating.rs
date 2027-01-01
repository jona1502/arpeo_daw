//! Hinweise und Ziehbilder, die über der Oberfläche schweben.
//!
//! gpui zeichnet beide als eigene Wurzel: sie erben nichts, auch nicht die Schrift. Ohne Angabe
//! fragt gpui nach der Schrift des Systems und stürzt ab, wenn es keine der erwarteten findet.
//! Deshalb gehen alle Hinweise und Ziehbilder über [`Floating`], nie direkt über `tooltip` oder
//! `on_drag` von gpui. Menüs und Dialoge mit `deferred` erben dagegen von der äußeren Hülle der
//! Shell und brauchen nichts.

use gpui::{
    App, AppContext, Context, Entity, Global, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};

use crate::assets::FONT_FAMILY;

/// Hinweis und Ziehbild in der Schrift der Oberfläche.
pub trait Floating: StatefulInteractiveElement + Sized {
    /// Zeigt beim Überfahren den Hinweis, den `build` liefert.
    fn hint<V: Render>(self, build: impl Fn() -> V + 'static) -> Self {
        self.tooltip(move |_, cx| {
            let view = in_font(build(), cx);
            cx.new(|_| Hint(view)).into()
        })
    }

    /// Macht das Element ziehbar mit der Nutzlast `value`. Am Zeiger hängt, was `build` liefert.
    fn drag_image<T: 'static, V: Render>(
        self,
        value: T,
        build: impl Fn(&T) -> V + 'static,
    ) -> Self {
        self.on_drag(value, move |value, _, _, cx| in_font(build(value), cx))
    }
}

impl<E: StatefulInteractiveElement> Floating for E {}

/// Ob gerade keine Hinweise erscheinen. gpui zeigt einen schon geplanten Hinweis auch dann noch,
/// wenn inzwischen ein Klick ein Menü geöffnet hat, und zwar darüber.
#[derive(Default)]
struct HintsHidden(bool);

impl Global for HintsHidden {}

/// Blendet alle Hinweise aus, solange ein Menü offen ist.
pub fn hide_hints(hidden: bool, cx: &mut App) {
    if cx.try_global::<HintsHidden>().is_some_and(|h| h.0) != hidden {
        cx.set_global(HintsHidden(hidden));
    }
}

/// Ob [`hide_hints`] gerade gilt.
#[cfg(test)]
pub fn hints_hidden(cx: &App) -> bool {
    cx.try_global::<HintsHidden>().is_some_and(|h| h.0)
}

/// Ein Hinweis, leer solange [`hide_hints`] gilt.
struct Hint<V>(Entity<InFont<V>>);

impl<V: Render> Render for Hint<V> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hidden = cx.try_global::<HintsHidden>().is_some_and(|h| h.0);
        div().children((!hidden).then(|| self.0.clone()))
    }
}

/// Eine Ansicht mit der Schrift der Oberfläche darum.
struct InFont<V>(Entity<V>);

impl<V: Render> Render for InFont<V> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().font_family(FONT_FAMILY).child(self.0.clone())
    }
}

fn in_font<V: Render>(view: V, cx: &mut App) -> Entity<InFont<V>> {
    let view = cx.new(|_| view);
    cx.new(|_| InFont(view))
}

#[cfg(test)]
pub(crate) mod tests;
