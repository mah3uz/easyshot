pub(crate) trait Change<T> {
    fn apply(&self, to: &mut T);
    fn of(value: &T) -> Self;
}

impl<T: Clone> Change<T> for T {
    fn apply(&self, to: &mut T) {
        to.clone_from(self);
    }
    fn of(value: &T) -> T {
        value.clone()
    }
}

macro_rules! changes {
    ($($name:ident of $target:ty {
        $($(#[$attr:meta])* $field:ident: $ty:ty = $wire:tt,)*
    })*) => {$(
        #[derive(Debug, Clone, PartialEq, Default)]
        #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(
                $(#[$attr])*
                #[serde(default, skip_serializing_if = "Option::is_none", with = $wire)]
                pub $field: Option<$ty>,
            )*
        }

        impl $crate::ops::change::Change<$target> for $name {
            fn apply(&self, to: &mut $target) {
                $(if let Some(value) = &self.$field {
                    $crate::ops::change::Change::apply(value, &mut to.$field);
                })*
            }
            fn of(value: &$target) -> Self {
                value.into()
            }
        }

        impl From<&$target> for $name {
            fn from(value: &$target) -> Self {
                Self { $($field: Some($crate::ops::change::Change::of(&value.$field)),)* }
            }
        }
    )*};
}

macro_rules! from_default {
    ($($name:ident => $target:ty,)*) => {$(
        impl $crate::ops::wire::Wire<$target> for $name {
            fn wire(value: &$target) -> Self {
                $crate::ops::change::Change::of(value)
            }
            fn value(self) -> $target {
                let mut value = <$target>::default();
                $crate::ops::change::Change::apply(&self, &mut value);
                value
            }
        }
    )*};
}

macro_rules! adds {
    ($($(#[$doc:meta])* $name:ident {
        $($field:ident: $ty:ty = $wire:tt,)*
        $(? $maybe:ident: $maybe_ty:ty = $maybe_wire:tt,)*
    })*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq)]
        #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(
                #[serde(with = $wire)]
                pub $field: $ty,
            )*
            $(
                #[serde(default, skip_serializing_if = "Option::is_none", with = $maybe_wire)]
                pub $maybe: Option<$maybe_ty>,
            )*
        }
    )*};
}

macro_rules! item_changes {
    ($($name:ident for $id:ty, $target:ty {
        $(+ $own:ident: $own_ty:ty = $own_wire:tt,)*
        $($(#[$attr:meta])* $field:ident: $ty:ty = $wire:tt,)*
    })*) => {$(
        #[derive(Debug, Clone, PartialEq)]
        #[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            pub id: $crate::ops::wire::Ref<$id>,
            $(
                #[serde(default, skip_serializing_if = "Option::is_none", with = $own_wire)]
                pub $own: Option<$own_ty>,
            )*
            $(
                $(#[$attr])*
                #[serde(default, skip_serializing_if = "Option::is_none", with = $wire)]
                pub $field: Option<$ty>,
            )*
        }

        impl $name {
            pub fn new(id: impl Into<$crate::ops::wire::Ref<$id>>) -> Self {
                Self { id: id.into(), $($own: None,)* $($field: None,)* }
            }

            fn change(&self, to: &mut $target) {
                $(if let Some(value) = &self.$field {
                    $crate::ops::change::Change::apply(value, &mut to.$field);
                })*
            }
        }
    )*};
}

macro_rules! settings {
    ($($name:ident, $place:literal, $($field:ident).+;)*) => {$(
        impl $name {
            pub(super) fn run(&self, edit: &mut $crate::ops::edit::Edit) -> $crate::ops::edit::Result<()> {
                edit.place = $place.into();
                $crate::ops::change::Change::apply(self, &mut edit.doc.$($field).+);
                Ok(())
            }
        }
    )*};
}
