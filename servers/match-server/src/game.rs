// SPDX-License-Identifier: GPL-3.0-or-later

// Canned game content for the relay.
//
// SRP is a mock (see the repo AGENTS.md): the match server does NOT simulate the
// full game. It relays player updates between clients and translates each
// lobby-selected profile into the runtime state the client needs to spawn.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use survarium::player_input::{
    player, player_inventory_slot, player_stamina, player_state, weapon_core, weapon_core_state,
    weapon_targets,
};
use survarium::player_profile::raw::{
    game_team_id, inventory_item_instance, player_profile as raw_player_profile, profile_slot_enum,
};
use vostok::math::float3;

use crate::message::ServerGameMessageKind;
use crate::message::server_message::raw::game_mode_type;

/// `MatchOptions` describing the (mock) match. `player_count` reflects the live
/// roster so the client knows how many `PlayerProfile`s to expect.
pub fn match_options(player_count: u8) -> ServerGameMessageKind {
    ServerGameMessageKind::MatchOptions {
        map_id: 0,
        map_name: MapProfile::current().map_name.to_string(),
        match_mode: game_mode_type::gather_victory_items,
        player_count,
        victory_item_count: 10, // batteries
        respawn_time: 10,
        // Required match metadata only. The demo never sends the status/time
        // messages that activate or advance the stock client's match timer.
        match_time: 15 * 60,
    }
}

/// Adapt the exact lobby-selected loadout for one recipient's match roster.
pub fn player_profile(
    mut profile: raw_player_profile,
    player_id: u8,
    team: game_team_id,
    name: &str,
    is_local: bool,
) -> raw_player_profile {
    let name = wire_profile_name(name, player_id);
    profile.account_id = u32::from(player_id);
    profile.team = team;
    profile.is_local = is_local;
    profile.profile_name = [0; 32];
    profile.profile_name[..name.len()].copy_from_slice(name.as_bytes());
    apply_loadout_profile(&mut profile);
    profile
}

/// `SRP_MATCH_LOADOUT_PROFILE`: `configured` (default) keeps the selected loadout;
/// `stock-v0100b` is for map-only v0.100b databases, which intentionally contain
/// no imported equipment: keep the weapons and their ammunition, but do not
/// advertise armor dictionary IDs that may not exist in the target's stock
/// items dictionary.
fn apply_loadout_profile(profile: &mut raw_player_profile) {
    match std::env::var("SRP_MATCH_LOADOUT_PROFILE").as_deref() {
        Ok("stock-v0100b") => {
            use profile_slot_enum::*;

            for slot in [
                helmet_slot,
                mask_slot,
                torso_slot,
                back_slot,
                pants_slot,
                gloves_slot,
                boots_slot,
            ] {
                profile.slots[slot as usize] = Default::default();
            }
        }
        Ok("configured") | Err(_) => {}
        Ok(other) => panic!(
            "unknown SRP_MATCH_LOADOUT_PROFILE {other:?}; expected configured or stock-v0100b"
        ),
    }
}

/// The stock profile payload requires 4–29 bytes and cannot carry an embedded
/// NUL. Login identity is intentionally permissive, so make a safe display name
/// at this wire boundary instead of letting a user-provided email panic the
/// entire match thread.
fn wire_profile_name(name: &str, player_id: u8) -> String {
    let mut end = name.len().min(29);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let name = &name[..end];
    if name.len() > 3 && !name.contains('\0') {
        name.to_owned()
    } else {
        format!("player_{player_id}")
    }
}

/// The map a match is played on and its two spawns, one per team, chosen by
/// `SRP_MAP_PROFILE` (default: the stock level_03 evening). The match server
/// randomly assigns these points to joining peers.
#[derive(Clone, Copy, Debug)]
struct MapProfile {
    map_name: &'static str,
    local_spawn: [f32; 3],
    remote_spawn: [f32; 3],
    orientation: f32,
}

impl MapProfile {
    fn current() -> &'static Self {
        static CURRENT: OnceLock<MapProfile> = OnceLock::new();
        CURRENT.get_or_init(Self::selected)
    }

    fn selected() -> Self {
        let name = std::env::var("SRP_MAP_PROFILE")
            .unwrap_or_else(|_| "level03-evening-0100b".to_string());
        match name.as_str() {
            "level03-evening-0100b" => Self {
                map_name: "level_03_evn",
                local_spawn: [-7.76438, 13.95794, -31.85271],
                remote_spawn: [-9.33856, 47.47741, -25.15140],
                orientation: 10.0,
            },
            // Shadow of Chernobyl multiplayer maps, converted by resource-porter.
            // Spawns are the map centre from the converted extent, high enough
            // to drop onto the geometry: the source respawn points live in
            // level.spawn, which the converter does not read yet.
            "soc-mp-pool" => Self {
                map_name: "soc_mp_pool",
                // Derived from the collision mesh, not the bounding box: the
                // centre of mp_pool's box is the bottom of the pool.
                // 769 units of floor at deck level, 5.35m of headroom.
                local_spawn: [25.44, 0.50, -31.18],
                remote_spawn: [30.93, 0.66, -37.48],
                orientation: 0.0,
            },
            // A/B control: identical map, but its client project keeps every
            // template scene object instead of dropping the positional ones.
            "soc-mp-pool-keepobjects" => Self {
                map_name: "soc_mp_pool_k",
                local_spawn: [20.4, 15.0, -37.0],
                remote_spawn: [17.9, 15.0, -34.5],
                orientation: 0.0,
            },
            // A/B control: identical map with no collision archive at all, so the
            // template's own collision stays. Isolates the collision-only model,
            // a shape v0.100b never ships.
            "soc-mp-pool-nocollision" => Self {
                map_name: "soc_mp_pool_n",
                local_spawn: [20.4, 15.0, -37.0],
                remote_spawn: [17.9, 15.0, -34.5],
                orientation: 0.0,
            },
            "soc-darkvalley" => Self {
                map_name: "soc_mp_darkvalley",
                // The map's own MP team bases, from level.spawn.
                local_spawn: [233.06, 2.4, -246.13],
                remote_spawn: [333.43, 2.3, -215.36],
                orientation: 0.0,
            },
            "soc-cordon" => Self {
                map_name: "soc_cordon",
                // Cordon declares no team base, and its widest flat ground is an
                // empty field. This is standable ground 0.4u from the densest
                // cluster of AI graph points -- the inhabited centre.
                local_spawn: [-140.99, -29.19, -362.48],
                remote_spawn: [-141.70, -29.19, -360.17],
                orientation: 0.0,
            },
            // The rest of Shadow of Chernobyl's multiplayer roster. Every spawn
            // below is the map's own `zone_team_base`, read out of level.spawn
            // by `soc-spawn-candidates`: the two teams' bases become the local
            // and remote spawns, which is what they were authored as. Only
            // mp_bath declares none, and falls back to the ranked ground.
            //
            // Each sits 1.5m above the authored height. X-Ray placed a team
            // base *on* the floor and spawned a character standing on it;
            // v0.100b puts the capsule's centre where it is told, so the
            // authored height buries the lower half in the floor and the player
            // falls through the map. Landing from 1.5m costs nothing.
            "soc-rostok" => Self {
                map_name: "soc_mp_rostok",
                local_spawn: [-101.33, -35.16, 15.89],
                remote_spawn: [5.57, -31.26, -112.12],
                orientation: 0.0,
            },
            "soc-factory" => Self {
                map_name: "soc_mp_factory",
                local_spawn: [32.00, 2.71, 43.98],
                remote_spawn: [27.43, 1.83, -73.72],
                orientation: 0.0,
            },
            "soc-atp" => Self {
                map_name: "soc_mp_atp",
                local_spawn: [139.13, -5.22, -69.30],
                remote_spawn: [134.33, -5.66, 25.37],
                orientation: 0.0,
            },
            "soc-railroad" => Self {
                map_name: "soc_mp_railroad",
                local_spawn: [66.39, 2.59, 63.64],
                remote_spawn: [-32.60, 2.75, -108.00],
                orientation: 0.0,
            },
            "soc-lost-village" => Self {
                map_name: "soc_mp_lost_village",
                local_spawn: [83.82, 6.50, -61.79],
                remote_spawn: [-13.05, 12.61, -66.51],
                orientation: 0.0,
            },
            "soc-military-1" => Self {
                map_name: "soc_mp_military_1",
                local_spawn: [-59.54, -9.72, -47.65],
                remote_spawn: [-43.35, -9.45, 52.62],
                orientation: 0.0,
            },
            "soc-military-2" => Self {
                map_name: "soc_mp_military_2",
                local_spawn: [-342.36, -19.71, 254.88],
                remote_spawn: [-288.10, -19.82, 295.73],
                orientation: 0.0,
            },
            "soc-agroprom" => Self {
                map_name: "soc_mp_agroprom",
                local_spawn: [-39.34, 1.77, 38.92],
                remote_spawn: [59.76, 3.27, -35.95],
                orientation: 0.0,
            },
            "soc-workshop" => Self {
                map_name: "soc_mp_workshop",
                local_spawn: [-14.53, 2.48, -56.64],
                remote_spawn: [-30.50, 2.81, 47.73],
                orientation: 0.0,
            },
            "soc-bath" => Self {
                map_name: "soc_mp_bath",
                // No team base declared, and the ranked-ground fallback put the
                // player *under* the map: `convert::spawn` reported
                // [19.43, 1.78, 16.27], but `soc-probe-ground` finds seven
                // collision layers over that column and the lowest upward face
                // is concrete at y=4.43 -- so 1.78 is 2.7m below the building's
                // ground floor, and the player spawned beneath it and fell out
                // of the world. The heuristic's height is not the height of the
                // surface it measured; trust the probe.
                //
                // 4.43 is the floor, 8.62 the ceiling above it, and the three
                // neighbouring columns agree, so this is a room rather than a
                // ledge.
                local_spawn: [19.43, 5.93, 16.27],
                remote_spawn: [16.93, 5.93, 18.77],
                orientation: 0.0,
            },
            // Clear Sky multiplayer, converted through resource-porter's
            // X-Ray path. These are authored team 1 and team 2 actor respawns
            // from level.game; 0.5m standing clearance is added to their floor
            // heights for the target capsule.
            "cs-training-camp" => Self {
                map_name: "cs_training_camp",
                local_spawn: [32.927, -0.043, -32.941],
                remote_spawn: [4.089, -0.694, 39.012],
                orientation: 0.0,
            },
            // F.E.A.R. multiplayer, from build-lilith-map. Spawns are authored
            // `GameStartPoint`s out of the world's own object list (see the
            // port manifest's `start_points`), at the authored height: F.E.A.R.
            // places a start point about 1.5m above the floor already --
            // Office's floor under the first spawn is at -11.04 and the point
            // at -9.54 -- so unlike the SoC team bases no capsule-centre lift
            // is added on top.
            "fear-clone" => Self {
                map_name: "fear_clone",
                local_spawn: [-38.31, -7.20, -3.06],
                remote_spawn: [-9.38, 6.15, 33.45],
                orientation: 0.0,
            },
            "fear-forgotten-factory" => Self {
                map_name: "fear_forgotten_factory",
                local_spawn: [82.52, -0.57, 28.71],
                remote_spawn: [92.36, -7.13, 22.93],
                orientation: 0.0,
            },
            "fear-museum" => Self {
                map_name: "fear_museum",
                local_spawn: [35.88, -101.49, 17.62],
                remote_spawn: [50.68, -102.99, 28.42],
                orientation: 0.0,
            },
            "fear-train-yard" => Self {
                map_name: "fear_train_yard",
                local_spawn: [14.67, -3.15, 4.56],
                remote_spawn: [21.24, -9.54, -4.55],
                orientation: 0.0,
            },
            "fear-bedlam" => Self {
                map_name: "fear_bedlam",
                local_spawn: [13.65, -6.33, 23.50],
                remote_spawn: [5.78, -6.34, -5.90],
                orientation: 0.0,
            },
            "fear-asylum" => Self {
                map_name: "fear_asylum",
                local_spawn: [22.32, -2.30, -26.68],
                remote_spawn: [-16.68, -8.57, -52.98],
                orientation: 0.0,
            },
            "fear-cafeteria" => Self {
                map_name: "fear_cafeteria",
                local_spawn: [-33.18, -2.01, -4.32],
                remote_spawn: [-8.18, -2.01, 19.68],
                orientation: 0.0,
            },
            "fear-campus" => Self {
                map_name: "fear_campus",
                local_spawn: [1.50, -17.75, 9.02],
                remote_spawn: [-13.90, -21.75, 8.52],
                orientation: 0.0,
            },
            "fear-construction" => Self {
                map_name: "fear_construction",
                local_spawn: [84.00, 28.65, -30.97],
                remote_spawn: [80.30, 22.65, -10.72],
                orientation: 0.0,
            },
            "fear-deadwood" => Self {
                map_name: "fear_deadwood",
                local_spawn: [12.50, -14.81, -85.00],
                remote_spawn: [14.50, -14.81, -87.00],
                orientation: 0.0,
            },
            "fear-depot" => Self {
                map_name: "fear_depot",
                local_spawn: [52.00, 0.55, 28.00],
                remote_spawn: [48.00, 0.55, 28.00],
                orientation: 0.0,
            },
            "fear-docks" => Self {
                map_name: "fear_docks",
                local_spawn: [-13.04, 4.11, 25.82],
                remote_spawn: [-4.74, 4.11, 1.42],
                orientation: 0.0,
            },
            "fear-evac" => Self {
                map_name: "fear_evac",
                local_spawn: [28.09, 2.11, -5.79],
                remote_spawn: [43.84, 10.90, 20.96],
                orientation: 0.0,
            },
            "fear-facility" => Self {
                map_name: "fear_facility",
                local_spawn: [-61.00, -1.95, -11.26],
                remote_spawn: [-63.00, -1.95, -9.76],
                orientation: 0.0,
            },
            "fear-factory" => Self {
                map_name: "fear_factory",
                local_spawn: [-55.35, -3.01, 6.75],
                remote_spawn: [-43.05, -3.01, 7.35],
                orientation: 0.0,
            },
            "fear-heliport" => Self {
                map_name: "fear_heliport",
                local_spawn: [45.24, 18.91, -64.76],
                remote_spawn: [43.24, 18.91, -61.76],
                orientation: 0.0,
            },
            "fear-hightech" => Self {
                map_name: "fear_hightech",
                local_spawn: [-10.30, -4.01, 21.30],
                remote_spawn: [0.25, -4.01, 10.80],
                orientation: 0.0,
            },
            "fear-labs" => Self {
                map_name: "fear_labs",
                local_spawn: [-6.50, 8.13, 46.94],
                remote_spawn: [-8.00, 8.13, 48.94],
                orientation: 0.0,
            },
            "fear-refinery" => Self {
                map_name: "fear_refinery",
                local_spawn: [-11.66, 0.55, -20.80],
                remote_spawn: [-17.86, 3.55, 0.00],
                orientation: 0.0,
            },
            "fear-spillkill" => Self {
                map_name: "fear_spillkill",
                local_spawn: [-38.80, -12.63, 17.56],
                remote_spawn: [-39.80, -12.61, 10.56],
                orientation: 0.0,
            },
            "fear-stockpile" => Self {
                map_name: "fear_stockpile",
                local_spawn: [52.84, -112.09, -18.36],
                remote_spawn: [54.34, -111.82, -22.86],
                orientation: 0.0,
            },
            "fear-streets" => Self {
                map_name: "fear_streets",
                local_spawn: [-18.75, -7.13, -53.45],
                remote_spawn: [-18.75, -7.13, -57.45],
                orientation: 0.0,
            },
            "fear-waterworks" => Self {
                map_name: "fear_waterworks",
                local_spawn: [45.50, -6.67, -28.02],
                remote_spawn: [47.00, -6.67, -30.02],
                orientation: 0.0,
            },
            // Office is an interior map and the engine resolves a spawn onto
            // the topmost collision over its column, so an indoor start point
            // puts the player on the building's roof. Start05 is the one
            // authored point whose column is open to the sky -- the port
            // drops sky-seal geometry, leaving the courtyard floor at -15.04
            // as that column's top surface.
            "fear-office" => Self {
                map_name: "fear_office",
                local_spawn: [86.88, -13.74, -16.57],
                remote_spawn: [86.88, -13.74, -16.07],
                orientation: 0.0,
            },
            "level03-native-0100b" => Self {
                map_name: "level_03",
                local_spawn: [48.593, 0.433, 16.238],
                remote_spawn: [46.093, 0.433, 18.738],
                orientation: 1.447,
            },
            "level04-011e" => Self {
                map_name: "level_04_011e",
                local_spawn: [-78.428, 5.611, 31.116],
                remote_spawn: [-75.928, 5.611, 33.616],
                orientation: -1.474,
            },
            "level04-011e-mono" => Self {
                map_name: "level_04_011e_mono",
                local_spawn: [-78.428, 5.611, 31.116],
                remote_spawn: [-75.928, 5.611, 33.616],
                orientation: -1.474,
            },
            "level01-day-020f" => Self {
                map_name: "level_01_day_020f",
                local_spawn: [90.887, 15.157, 62.428],
                remote_spawn: [88.387, 15.157, 64.928],
                orientation: 0.709,
            },
            "level01-day-020f-native" => Self {
                map_name: "level_01_day_020f_native",
                local_spawn: [90.887, 15.157, 62.428],
                remote_spawn: [88.387, 15.157, 64.928],
                orientation: 0.709,
            },
            "level02-day-020f" => Self {
                map_name: "level_02_day_020f",
                local_spawn: [22.422, 16.156, 191.68],
                remote_spawn: [19.922, 16.156, 194.18],
                orientation: -0.211,
            },
            "level02-day-020f-native" => Self {
                map_name: "level_02_day_020f_native",
                local_spawn: [22.422, 16.156, 191.68],
                remote_spawn: [19.922, 16.156, 194.18],
                orientation: -0.211,
            },
            "level03-day-020f" => Self {
                map_name: "level_03_day_020f",
                local_spawn: [75.552, 0.912, 5.131],
                remote_spawn: [73.052, 0.912, 7.631],
                orientation: 1.37,
            },
            "level03-day-020f-native" => Self {
                map_name: "level_03_day_020f_native",
                local_spawn: [75.552, 0.912, 5.131],
                remote_spawn: [73.052, 0.912, 7.631],
                orientation: 1.37,
            },
            "level03-day-020f-minimal" => Self {
                map_name: "level_03_020f_min",
                local_spawn: [48.593, 0.433, 16.238],
                remote_spawn: [46.093, 0.433, 18.738],
                orientation: 1.447,
            },
            "level03-day-020f-visuals" => Self {
                map_name: "level_03_020f_vis",
                local_spawn: [48.593, 0.433, 16.238],
                remote_spawn: [46.093, 0.433, 18.738],
                orientation: 1.447,
            },
            "level04-day-020f" => Self {
                map_name: "level_04_day_020f",
                local_spawn: [-81.393, 5.611, 27.846],
                remote_spawn: [-78.893, 5.611, 30.346],
                orientation: -1.556,
            },
            "level04-day-020f-native" => Self {
                map_name: "level_04_day_020f_native",
                local_spawn: [-81.393, 5.611, 27.846],
                remote_spawn: [-78.893, 5.611, 30.346],
                orientation: -1.556,
            },
            "level05-day-020f" => Self {
                map_name: "level_05_day_020f",
                local_spawn: [-73.311, 5.91, 10.033],
                remote_spawn: [-70.811, 5.91, 12.533],
                orientation: -1.46,
            },
            "level05-day-020f-native" => Self {
                map_name: "level_05_day_020f_native",
                local_spawn: [-73.311, 5.91, 10.033],
                remote_spawn: [-70.811, 5.91, 12.533],
                orientation: -1.46,
            },
            "level03-day-023h" => Self {
                map_name: "level_03_day_023h",
                local_spawn: [75.552, 0.912, 5.131],
                remote_spawn: [73.052, 0.912, 7.631],
                orientation: 1.37,
            },
            "lobby-playable" => Self {
                map_name: "lobby_playable_0100b",
                local_spawn: [-1.5, 0.25, 0.0],
                remote_spawn: [1.5, 0.25, 0.0],
                orientation: 0.0,
            },
            "stk2-a02-blockpost-slice" => Self {
                map_name: "stk2_a02_blockpost_slice",
                local_spawn: [-1.5, 0.25, 0.0],
                remote_spawn: [1.5, 0.25, 0.0],
                orientation: 0.0,
            },
            "stk2-a02-full" => Self {
                map_name: "stk2_a02_full",
                local_spawn: [0.0, 1.0, 0.0],
                remote_spawn: [2.5, 1.0, 2.5],
                orientation: 0.0,
            },
            "stk2-bar-shooting-gallery-derived" => Self {
                map_name: "stk2_bar_gallery",
                local_spawn: [-2.0, 0.25, 0.0],
                remote_spawn: [2.0, 0.25, 0.0],
                orientation: 0.0,
            },
            other => panic!(
                "unknown SRP_MAP_PROFILE {other:?}; expected level03-evening-0100b, \
                 level03-native-0100b, level04-011e, level04-011e-mono, level01-day-020f, \
                 level01-day-020f-native, \
                 level02-day-020f, level02-day-020f-native, level03-day-020f, \
                 level03-day-020f-native, \
                 level03-day-020f-minimal, \
                 level03-day-020f-visuals, level04-day-020f, \
                 level04-day-020f-native, level05-day-020f, level05-day-020f-native, \
                 level03-day-023h, \
                 lobby-playable, \
                 stk2-a02-blockpost-slice, stk2-a02-full, or \
                 stk2-bar-shooting-gallery-derived"
            ),
        }
    }
}

pub fn spawn_position_count() -> usize {
    2
}

fn spawn_position(spawn_index: usize) -> float3 {
    let map = MapProfile::current();
    let [x, y, z] = [map.local_spawn, map.remote_spawn][spawn_index % spawn_position_count()];
    float3 { x, y, z }
}

/// Position updates seen, for rate-limiting the optional position log.
static PLAYER_UPDATES_SEEN: AtomicU64 = AtomicU64::new(0);

/// The client tells the server where it is thirty times a second, and the
/// server has nothing to do with it. It is the only way to answer "where was I
/// when that happened", which every report about spawns, holes in the collision
/// and dark patches turns out to need. Off unless `SRP_LOG_PLAYER_POSITION` is
/// set, and rate-limited, because the raw stream is unreadable.
pub fn log_player_position(player_id: u8, player_state: &player_state) {
    if std::env::var_os("SRP_LOG_PLAYER_POSITION").is_none() {
        return;
    }
    let seen = PLAYER_UPDATES_SEEN.fetch_add(1, Ordering::Relaxed);
    if seen % 30 == 0 {
        let at = player_state.translation_w;
        log::info!(
            "player {player_id} at [{:.2}, {:.2}, {:.2}] facing {:.2}",
            at.x,
            at.y,
            at.z,
            player_state.euler_angle_y
        );
    }
}

pub fn active_weapon_slot(profile: &raw_player_profile) -> Option<profile_slot_enum> {
    [
        profile_slot_enum::weapon1_slot,
        profile_slot_enum::weapon2_slot,
    ]
    .into_iter()
    .find(|slot| profile.slots[*slot].id != 0)
}

pub fn active_weapon_dict_id(profile: &raw_player_profile) -> Option<u16> {
    active_weapon_slot(profile).map(|slot| profile.slots[slot].dict_id)
}

fn ammo_slots_for_weapon(weapon_slot: profile_slot_enum) -> [profile_slot_enum; 2] {
    match weapon_slot {
        profile_slot_enum::weapon1_slot => [
            profile_slot_enum::ammo1_weapon1_slot,
            profile_slot_enum::ammo2_weapon1_slot,
        ],
        profile_slot_enum::weapon2_slot => [
            profile_slot_enum::ammo1_weapon2_slot,
            profile_slot_enum::ammo2_weapon2_slot,
        ],
        _ => unreachable!("not a weapon slot"),
    }
}

fn magazine_capacity(dict_id: u16) -> u16 {
    // Minimal 0.100b demo configuration. The final engine-backed server should
    // replace this table with values loaded from the reconstructed item configs.
    match dict_id {
        12 => 10,     // TOZ-122
        13 => 30,     // AK-74u
        14 => 5,      // Remington 700
        15 => 8,      // Remington 870
        16 | 17 => 2, // TOZ-34 / TOZ-66
        18 => 8,      // TT-33
        19 => 30,     // Vityaz
        55 => 32,     // Uzi
        56 => 6,      // Magnum
        64 => 12,     // Fort-17
        _ => 1,
    }
}

fn has_chamber_state(dict_id: u16) -> bool {
    matches!(dict_id, 12 | 14 | 15)
}

fn runtime_amount(item: inventory_item_instance) -> u16 {
    item.condition_or_stack
        .min(item.amount_in_inventory)
        .min(u32::from(u16::MAX)) as u16
}

fn runtime_weapon(
    weapon_slot: profile_slot_enum,
    item: inventory_item_instance,
    profile: &raw_player_profile,
    active_slot: profile_slot_enum,
) -> weapon_core {
    let ammo_slots = ammo_slots_for_weapon(weapon_slot);
    let ammo_slot = ammo_slots
        .into_iter()
        .find(|slot| profile.slots[*slot].id != 0)
        .unwrap_or(profile_slot_enum::max_slots_count);
    let is_active = weapon_slot == active_slot;

    weapon_core {
        // `inventory_item::serialize`: current weapon condition.
        inventory_item: item.condition_or_stack.min(u32::from(u16::MAX)) as u16,
        random_seed: 0,
        normal_random_seed: 1,
        weapon_target: if is_active {
            weapon_targets::idle
        } else {
            weapon_targets::inactive
        },
        old_actions_mask: 0,
        ammo_in_magazine: magazine_capacity(item.dict_id),
        bullets_in_queue: 0,
        fire_queue_type: 0,
        ammo_slot,
        is_there_chamber_a_round_state: has_chamber_state(item.dict_id).then_some(true),
        weapon_core_state: Some(weapon_core_state {
            is_shown: is_active,
            active_hands: u8::from(is_active),
            start_transition_time_in_ms_lhs: 10,
            start_transition_time_in_ms_rhs: 10,
            // All weapon FSMs put inactive at 0 and idle at 3.
            weapon_sound_target_state: (if is_active { 3 } else { 0 }, None),
            logic_sprint_target_state: (0, None),
        }),
    }
}

/// Runtime state matching the lobby-selected profile, at the chosen spawn.
pub fn spawn_content(spawn_index: usize, profile: &raw_player_profile) -> player {
    let active_slot = active_weapon_slot(profile).unwrap_or(profile_slot_enum::weapon1_slot);
    let mut player_inventory = Vec::new();
    for slot_index in
        profile_slot_enum::weapon1_slot as usize..profile_slot_enum::max_slots_count as usize
    {
        let slot = bytemuck::checked::cast::<u8, profile_slot_enum>(slot_index as u8);
        let item = profile.slots[slot];
        if item.id == 0 {
            continue;
        }
        if matches!(
            slot,
            profile_slot_enum::weapon1_slot | profile_slot_enum::weapon2_slot
        ) {
            player_inventory.push(player_inventory_slot::weapon_slot(runtime_weapon(
                slot,
                item,
                profile,
                active_slot,
            )));
        } else {
            player_inventory.push(player_inventory_slot::item_amount(runtime_amount(item)));
        }
    }

    player {
        position: spawn_position(spawn_index),
        orientation: MapProfile::current().orientation,
        look_pitch: 0.2,
        is_alive: true,
        server_current_active_slot: active_slot,
        server_target_active_slot: active_slot,
        player_stamina: player_stamina {
            value: 100.,
            last_spending_time_in_ms: 10,
            last_tick_time_in_ms: 10,
            lower_threshold_was_reached: false,
        },
        player_inventory,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn profile_name(name: &str) -> String {
        let selected = raw_player_profile::new_dummy(1, 10, "selected");
        let profile = player_profile(selected, 7, game_team_id::team_1, name, true);
        CStr::from_bytes_until_nul(&profile.profile_name)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn sanitizes_profile_names_for_the_stock_wire_format() {
        assert_eq!(profile_name("abc"), "player_7");
        assert_eq!(
            profile_name("abcdefghijklmnopqrstuvwxyz0123456789"),
            "abcdefghijklmnopqrstuvwxyz012"
        );
        assert_eq!(profile_name("valid@example.com"), "valid@example.com");
        assert_eq!(profile_name("bad\0name"), "player_7");
    }

    #[test]
    fn spawn_loadout_serializes_every_selected_runtime_item() {
        let profile = raw_player_profile::new_dummy(1, 10, "selected");
        let player = spawn_content(0, &profile);
        assert_eq!(player.player_inventory.len(), 10);

        let player_inventory_slot::weapon_slot(weapon) = player.player_inventory[0] else {
            panic!("weapon state must precede its ammo slot states");
        };
        assert_eq!(weapon.inventory_item, 100);
        assert_eq!(weapon.ammo_in_magazine, 30);
        assert_eq!(weapon.bullets_in_queue, 0);
        assert_eq!(weapon.ammo_slot, profile_slot_enum::ammo1_weapon1_slot);
        assert_eq!(
            player.player_inventory[1],
            player_inventory_slot::item_amount(10_000)
        );
        assert_eq!(
            player.player_inventory[2],
            player_inventory_slot::item_amount(10_000)
        );

        let player_inventory_slot::weapon_slot(second_weapon) = player.player_inventory[3] else {
            panic!("second selected weapon must have runtime state");
        };
        assert_eq!(second_weapon.ammo_in_magazine, 5);
        assert_eq!(
            second_weapon.ammo_slot,
            profile_slot_enum::ammo1_weapon2_slot
        );
        assert_eq!(second_weapon.is_there_chamber_a_round_state, Some(true));
        assert_eq!(
            player.player_inventory[4],
            player_inventory_slot::item_amount(10_000)
        );
        assert_eq!(
            player.player_inventory[5],
            player_inventory_slot::item_amount(10_000)
        );
    }

    #[test]
    fn match_profile_preserves_selected_slots() {
        let mut selected = raw_player_profile::new_dummy(1, 10, "selected");
        selected.slots[profile_slot_enum::weapon1_slot].dict_id = 55;
        let adapted = player_profile(selected, 1, game_team_id::team_2, "player", true);

        assert_eq!(adapted.slots, selected.slots);
        assert_eq!(adapted.team, game_team_id::team_2);
        assert!(adapted.is_local);
    }
}
