use super::{VERSION_ARG, check_path};
use crate::{ArgValue, RouteArgs};
use std::path::PathBuf;

pub const MAX_BATCH_BYTES: usize = 1 << 20;

const PROJECT_ARG: &str = "project";
const BATCH_ARG: &str = "batch";
const STEPS_ARG: &str = "steps";
const BASE_REV_ARG: &str = "base_rev";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StudioAsk {
    Read,
    Apply(String),
    Undo { steps: u32, base_rev: Option<u64> },
    Redo { steps: u32, base_rev: Option<u64> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioRoute {
    pub project: PathBuf,
    pub ask: StudioAsk,
}

impl StudioRoute {
    const NAMES: [&'static str; 4] = [
        "agent/studio-read",
        "agent/studio-apply",
        "agent/studio-undo",
        "agent/studio-redo",
    ];

    fn index(&self) -> usize {
        match self.ask {
            StudioAsk::Read => 0,
            StudioAsk::Apply(_) => 1,
            StudioAsk::Undo { .. } => 2,
            StudioAsk::Redo { .. } => 3,
        }
    }

    pub(super) fn is_name(name: &str) -> bool {
        Self::NAMES.contains(&name)
    }

    pub fn route_name(&self) -> &'static str {
        Self::NAMES[self.index()]
    }

    pub fn command_args(&self) -> Vec<&'static str> {
        let verb = ["describe", "apply", "undo", "redo"][self.index()];
        vec!["agent", "studio", verb]
    }

    pub(super) fn write_args(&self, args: &mut RouteArgs) {
        let mut put = |k: &str, v: ArgValue| {
            args.0.insert(k.to_owned(), v);
        };
        let project = self.project.to_string_lossy().into_owned();
        put(PROJECT_ARG, ArgValue::Str(project));
        match &self.ask {
            StudioAsk::Read => {}
            StudioAsk::Apply(batch) => put(BATCH_ARG, ArgValue::Str(batch.clone())),
            StudioAsk::Undo { steps, base_rev } | StudioAsk::Redo { steps, base_rev } => {
                put(STEPS_ARG, ArgValue::Int(i64::from(*steps)));
                if let Some(rev) = base_rev {
                    // No document reaches such a rev, so the highest number is refused as it would be.
                    let rev = i64::try_from(*rev).unwrap_or(i64::MAX);
                    put(BASE_REV_ARG, ArgValue::Int(rev));
                }
            }
        }
    }

    pub(super) fn parse(name: &str, args: &RouteArgs) -> Result<StudioRoute, String> {
        let own: &[&str] = match name {
            "agent/studio-read" => &[],
            "agent/studio-apply" => &[BATCH_ARG],
            _ => &[STEPS_ARG, BASE_REV_ARG],
        };
        let known = |k: &str| k == VERSION_ARG || k == PROJECT_ARG || own.contains(&k);
        if let Some(extra) = args.0.keys().find(|k| !known(k)) {
            return Err(format!("unknown argument {extra}"));
        }
        let project = match args.0.get(PROJECT_ARG) {
            Some(ArgValue::Str(s)) => check_path(s)?,
            _ => return Err(format!("{PROJECT_ARG} must be a folder")),
        };
        let steps = || match args.0.get(STEPS_ARG) {
            Some(ArgValue::Int(n)) => u32::try_from(*n).ok().filter(|n| *n > 0),
            _ => None,
        };
        let steps = || steps().ok_or_else(|| format!("{STEPS_ARG} must be 1 or more"));
        let base_rev = || match args.0.get(BASE_REV_ARG) {
            None => Ok(None),
            Some(ArgValue::Int(n)) if *n >= 0 => Ok(Some(n.unsigned_abs())),
            Some(_) => Err(format!("{BASE_REV_ARG} must be a whole number, 0 or more")),
        };
        let ask = match name {
            "agent/studio-read" => StudioAsk::Read,
            "agent/studio-apply" => match args.0.get(BATCH_ARG) {
                Some(ArgValue::Str(batch)) if batch.len() <= MAX_BATCH_BYTES => {
                    StudioAsk::Apply(batch.clone())
                }
                Some(ArgValue::Str(_)) => return Err(format!("{BATCH_ARG} is over 1 MiB")),
                _ => return Err(format!("{BATCH_ARG} must be a string")),
            },
            "agent/studio-undo" => StudioAsk::Undo {
                steps: steps()?,
                base_rev: base_rev()?,
            },
            _ => StudioAsk::Redo {
                steps: steps()?,
                base_rev: base_rev()?,
            },
        };
        Ok(StudioRoute { project, ask })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentRoute, Error, Route};

    fn route(ask: StudioAsk) -> Route {
        Route::Agent(AgentRoute::Studio(StudioRoute {
            project: "/v/demo.easyshot".into(),
            ask,
        }))
    }

    #[test]
    fn each_request_round_trips_and_no_link_reaches_it() {
        for ask in [
            StudioAsk::Read,
            StudioAsk::Apply(r#"{"ops":[]}"#.into()),
            StudioAsk::Undo {
                steps: 2,
                base_rev: Some(7),
            },
            StudioAsk::Redo {
                steps: 1,
                base_rev: None,
            },
        ] {
            let route = route(ask);
            let name = route.as_str();
            assert_eq!(Route::parse(&name, &route.args()).unwrap(), route);
            let url = format!("easyshot://{name}");
            assert!(matches!(
                Route::from_url(&url),
                Err(Error::UrlNotAllowed(_))
            ));
        }
    }

    #[test]
    fn what_is_too_large_or_not_known_is_refused() {
        let refused = |ask: StudioAsk, key: &str, value: ArgValue| {
            let route = route(ask);
            let mut args = route.args();
            args.0.insert(key.into(), value);
            let parsed = Route::parse(&route.as_str(), &args);
            assert!(matches!(parsed, Err(Error::InvalidArgs { .. })), "{key}");
        };
        let apply = || StudioAsk::Apply("{}".into());
        let undo = || StudioAsk::Undo {
            steps: 1,
            base_rev: None,
        };
        let text = |s: &str| ArgValue::Str(s.into());
        refused(apply(), "batch", text(&"x".repeat(MAX_BATCH_BYTES + 1)));
        refused(apply(), "batch", ArgValue::Int(1));
        refused(apply(), "project", text("demo.easyshot"));
        refused(apply(), "steps", ArgValue::Int(1));
        refused(StudioAsk::Read, "batch", text("{}"));
        refused(StudioAsk::Read, "version", ArgValue::Int(2));
        refused(undo(), "steps", ArgValue::Int(0));
        refused(undo(), "base_rev", ArgValue::Int(-1));
    }
}
