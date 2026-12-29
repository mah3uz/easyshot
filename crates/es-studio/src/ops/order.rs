use super::edit::{Edit, Item, Result};
use super::wire::Ref;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `forward` and `back` pass the nearest one that is seen at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    Forward,
    Back,
    ToFront,
    ToBack,
}

pub(super) fn reorder<T: Item>(
    edit: &mut Edit,
    id: &Ref<T::Id>,
    to: Order,
    is_seen_with: impl Fn(&T, &T) -> bool,
) -> Result<()> {
    let index = edit.find::<T>("id", id)?;
    let all = T::all_mut(&mut edit.doc);
    let item = all[index].clone();
    let is_seen = |other: &T| is_seen_with(&item, other);
    let to = match to {
        Order::Forward => {
            let above = all[index + 1..].iter().position(is_seen);
            above.map_or(index, |n| index + 1 + n)
        }
        Order::Back => {
            let below = all[..index].iter().rposition(is_seen);
            below.unwrap_or(index)
        }
        Order::ToFront => all.len() - 1,
        Order::ToBack => 0,
    };
    if to != index {
        all.remove(index);
        edit.moved = Some(item.id().to_string());
        T::all_mut(&mut edit.doc).insert(to, item);
    }
    Ok(())
}
