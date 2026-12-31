use safer_ffi::prelude::*;
use std::sync::{Mutex, PoisonError};
use windows::{
    Networking::Connectivity::{
        ConnectionProfile, NetworkConnectivityLevel, NetworkCostType, NetworkInformation, NetworkStatusChangedEventHandler,
    },
    core::Result,
};

#[derive_ReprC]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoomNetwork {
    connected: bool,
    metered: bool,
}

const UNKNOWN: LoomNetwork = LoomNetwork { connected: true, metered: true };

static OBSERVED: Mutex<bool> = Mutex::new(false);

fn network(level: NetworkConnectivityLevel, cost: NetworkCostType, over_limit: bool, roaming: bool) -> LoomNetwork {
    LoomNetwork {
        connected: level != NetworkConnectivityLevel::None,
        metered: over_limit || roaming || matches!(cost, NetworkCostType::Fixed | NetworkCostType::Variable),
    }
}

fn describe(profile: &ConnectionProfile) -> Result<LoomNetwork> {
    let cost = profile.GetConnectionCost()?;
    Ok(network(profile.GetNetworkConnectivityLevel()?, cost.NetworkCostType()?, cost.OverDataLimit()?, cost.Roaming()?))
}

#[ffi_export]
pub fn loom_network_state() -> LoomNetwork {
    match NetworkInformation::GetInternetConnectionProfile() {
        Ok(profile) => describe(&profile).unwrap_or(UNKNOWN),
        Err(error) if error.code().is_ok() => LoomNetwork { connected: false, metered: false },
        Err(_) => UNKNOWN,
    }
}

#[ffi_export]
pub fn loom_network_observe(changed: extern "C" fn()) {
    let mut observed = OBSERVED.lock().unwrap_or_else(PoisonError::into_inner);
    if !*observed {
        let handler = NetworkStatusChangedEventHandler::new(move |_| {
            changed();
            Ok(())
        });
        *observed = NetworkInformation::NetworkStatusChanged(&handler).is_ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_routed_network_is_a_connection_and_a_limited_plan_roaming_or_an_exceeded_limit_costs_money() {
        use {NetworkConnectivityLevel as Level, NetworkCostType as Cost};
        let state = |level, cost, over_limit, roaming| {
            let LoomNetwork { connected, metered } = network(level, cost, over_limit, roaming);
            (connected, metered)
        };
        assert_eq!(state(Level::None, Cost::Unknown, false, false), (false, false));
        for level in [Level::LocalAccess, Level::ConstrainedInternetAccess, Level::InternetAccess] {
            assert_eq!(state(level, Cost::Unrestricted, false, false), (true, false));
        }
        for (cost, over_limit, roaming) in [(Cost::Fixed, false, false), (Cost::Variable, false, false), (Cost::Unrestricted, true, false), (Cost::Unknown, false, true)] {
            assert_eq!(state(Level::InternetAccess, cost, over_limit, roaming), (true, true));
        }
    }

    #[test]
    fn windows_answers_and_accepts_an_observer() {
        extern "C" fn changed() {}
        let profile = NetworkInformation::GetInternetConnectionProfile();
        assert_eq!(loom_network_state(), profile.and_then(|profile| describe(&profile)).unwrap_or(LoomNetwork { connected: false, metered: false }));
        loom_network_observe(changed);
        assert!(*OBSERVED.lock().unwrap());
    }
}
