use serde::Deserialize;

use super::element::HandleRefDto;
use crate::ir::Tooltip;
use crate::{Error, Result};

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum TooltipDto {
    Title(String),
    Live(Box<HandleRefDto>),
    Object(TooltipObjectDto),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TooltipObjectDto {
    title: String,
    #[serde(default)]
    lines: Vec<String>,
}

impl TooltipDto {
    /// The fixed tooltip, or `None` for one a handle supplies.
    pub(super) fn into_tooltip(self) -> Result<Option<Tooltip>> {
        let tooltip = match self {
            TooltipDto::Live(_) => return Ok(None),
            TooltipDto::Title(title) => Tooltip { title, lines: Vec::new() },
            TooltipDto::Object(TooltipObjectDto { title, lines }) => Tooltip { title, lines },
        };
        if tooltip.title.is_empty() {
            return Err(Error::Validation("tooltip title must not be empty".into()));
        }
        Ok(Some(tooltip))
    }
}
