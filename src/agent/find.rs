use super::Item;
use crate::i18n::tr;
use crate::theme::{self, c};
use crate::workbench::Workbench;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputEvent, InputState},
    Disableable, IconName, Selectable, Sizable,
};
use gpui_kit::*;

pub(super) struct Find {
    input: Entity<InputState>,
    matches: Vec<usize>,
    cursor: usize,
    _subscription: Subscription,
}

impl Find {
    pub(super) fn selected(&self) -> Option<usize> {
        self.matches.get(self.cursor).copied()
    }
}

fn matches(items: &[Item], query: &str) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            Item::User(text) | Item::Text(text) if text.to_lowercase().contains(&needle) => Some(i),
            _ => None,
        })
        .collect()
}

impl Workbench {
    pub(super) fn render_chat_find_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("agent-find")
            .icon(IconName::Search)
            .ghost()
            .xsmall()
            .tab_stop(true)
            .selected(self.agent.find.is_some())
            .accessibility_label(tr("Find in chat"))
            .tooltip(tr("Find in chat"))
            .on_click(cx.listener(|this, _, w, cx| this.agent_find_focus(w, cx)))
    }

    fn agent_find_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.agent.find.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find in chat")));
            let subscription =
                cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
                    InputEvent::Change => this.agent_find_update(None, cx),
                    InputEvent::PressEnter { shift, .. } => {
                        this.agent_find_update(Some(!shift), cx)
                    }
                    _ => {}
                });
            self.agent.find = Some(Find {
                input,
                matches: Vec::new(),
                cursor: 0,
                _subscription: subscription,
            });
        }
        if let Some(find) = &self.agent.find {
            find.input.read(cx).focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn agent_find_update(&mut self, forwards: Option<bool>, cx: &mut Context<Self>) {
        let Some(find) = self.agent.find.as_ref() else {
            return;
        };
        let previous = find.selected();
        let matching = matches(&self.agent.items, &find.input.read(cx).value());
        let cursor = match (forwards, previous) {
            (Some(forwards), Some(previous)) if !matching.is_empty() => {
                match matching.binary_search(&previous) {
                    Ok(index) if forwards => (index + 1) % matching.len(),
                    Ok(index) => (index + matching.len() - 1) % matching.len(),
                    Err(index) if forwards => index % matching.len(),
                    Err(index) => (index + matching.len() - 1) % matching.len(),
                }
            }
            (Some(false), None) => matching.len().saturating_sub(1),
            _ => 0,
        };
        let target = matching.get(cursor).copied();
        if let Some(find) = self.agent.find.as_mut() {
            find.matches = matching;
            find.cursor = cursor;
        }
        if let Some(index) = target {
            self.agent.list.pause_following_tail();
            let start = self.agent.view_start.get();
            if index < start {
                self.agent.view_start.set(index.saturating_sub(8));
            }
            self.agent_sync_list();
            let start = self.agent.view_start.get();
            if let Some(row) = index.checked_sub(start) {
                self.agent.list.scroll_to(ListOffset {
                    item_ix: row + usize::from(start > 0),
                    offset_in_item: px(0.),
                });
            }
        }
        cx.notify();
    }

    fn agent_find_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.agent.find = None;
        self.agent_input_focus(cx).focus(window, cx);
        cx.notify();
    }

    pub(super) fn render_chat_find(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let find = self.agent.find.as_ref()?;
        let label = if find.input.read(cx).value().trim().is_empty() {
            String::new()
        } else if find.matches.is_empty() {
            tr("No messages match").to_string()
        } else {
            crate::trf!("{current} of {total} messages"; current => find.cursor + 1, total => find.matches.len())
        };
        Some(
            h_flex()
                .id("agent-find-bar")
                .w_full()
                .min_w_0()
                .flex_wrap()
                .gap_1()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(c(theme::BORDER))
                .child(
                    crate::ui::McInput::new(&find.input)
                        .small()
                        .cleanable(true)
                        .flex_1()
                        .min_w(theme::u(100.)),
                )
                .child(div().text_xs().text_color(c(theme::FG_MUTED)).child(label))
                .child(
                    Button::new("agent-find-prev")
                        .icon(IconName::ChevronUp)
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .accessibility_label(tr("Previous message match"))
                        .tooltip(tr("Previous message match"))
                        .disabled(find.matches.is_empty())
                        .on_click(
                            cx.listener(|this, _, _, cx| this.agent_find_update(Some(false), cx)),
                        ),
                )
                .child(
                    Button::new("agent-find-next")
                        .icon(IconName::ChevronDown)
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .accessibility_label(tr("Next message match"))
                        .tooltip(tr("Next message match"))
                        .disabled(find.matches.is_empty())
                        .on_click(
                            cx.listener(|this, _, _, cx| this.agent_find_update(Some(true), cx)),
                        ),
                )
                .child(
                    Button::new("agent-find-close")
                        .icon(IconName::CircleX)
                        .ghost()
                        .xsmall()
                        .tab_stop(true)
                        .accessibility_label(tr("Close chat search"))
                        .tooltip(tr("Close chat search"))
                        .on_click(cx.listener(|this, _, w, cx| this.agent_find_close(w, cx))),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, w, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.agent_find_close(w, cx);
                    }
                }))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{matches, Item};

    #[test]
    fn matches_user_and_agent_messages_without_case_sensitivity() {
        let items = [
            Item::User("Temukan RÉSUMÉ".into()),
            Item::Note("résumé".into(), false),
            Item::Text("Ada résumé di sini".into()),
        ];
        assert_eq!(matches(&items, " RéSUMé "), vec![0, 2]);
        assert!(matches(&items, " ").is_empty());
    }
}
