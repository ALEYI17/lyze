use std::collections::HashMap;

use bevy::prelude::*;
use godot::{classes::Input, prelude::*};
use godot_bevy::interop::{GodotAccess, GodotNodeHandle};

use crate::{
    characters::{
        components::{convictions::Convictions, state::Alive},
        enemies::enemy_encounter::{EnemyEncounterNode, get_player_starting_position},
        player_3d::Player3DNode,
    },
    events::{
        experience::GainExperienceEvent,
        respawn::RespawnEvent,
        stat_modifier::{ActiveStatsModifiers, TickStatModifiers},
    },
    godot_utils::nodes::{get_custom_area_3d, get_custom_character_body_3d},
    state::GameState,
};

#[derive(Event)]
pub struct EnterCombatEvent {
    pub player: Entity,
    pub enemy: Vec<Entity>,
    pub encounter: Entity,
    pub given_experience: u32,
}

#[derive(Event)]
pub struct NextTurn;

#[derive(Event)]
pub struct NextTurnTransition {
    pub entity: Entity,
}

#[derive(Event)]
pub struct TurnStarted {
    pub entity: Entity,
}

#[derive(Event)]
pub struct DiedInCombat {
    pub entity: Entity,
}

#[derive(Event)]
struct EndCombat {
    win: bool,
}

#[derive(Resource, Default)]
pub struct CombatTarget {
    pub target: Option<Entity>,
    index: usize,
}

#[derive(Resource, Default)]
pub struct TurnTransition {
    pub pending_entity: Option<Entity>,
    pub timer: Option<Timer>,
}

#[derive(Resource, Default)]
pub struct CombatResource {
    pub player: Option<Entity>,
    pub enemy: Vec<Entity>,
    pub encounter: Option<Entity>,
    activate: bool,
    pub turn_order: Vec<Entity>,
    pub current_turn: usize,
    pub given_experience: u32,
}

#[derive(Resource, Default)]
pub struct CombatConvictionsBackup {
    pub snapshots: HashMap<Entity, Convictions>,
}

impl CombatResource {
    pub fn next_turn(&mut self) {
        self.current_turn = (self.current_turn + 1) % self.turn_order.len();
    }

    pub fn current_entity(&self) -> Option<Entity> {
        self.turn_order.get(self.current_turn).copied()
    }
}

fn on_enter_combat(
    trigger: On<EnterCombatEvent>,
    mut combat_resource: ResMut<CombatResource>,
    state: Res<State<GameState>>,
    mut app_state: ResMut<NextState<GameState>>,
    mut combat_convictions: ResMut<CombatConvictionsBackup>,
    convictions: Query<&Convictions>,
    mut commands: Commands,
) {
    if combat_resource.activate {
        return;
    }

    if *state != GameState::Ingame3D {
        return;
    }

    let enemy = &trigger.event().enemy;

    let player = trigger.event().player;

    godot_print!("In Combat player: {}, with enemy: {:?}", player, enemy);

    combat_resource.enemy = enemy.clone();

    combat_resource.player = Some(player);

    combat_resource.turn_order.push(player);

    combat_resource.turn_order.extend(enemy.iter().copied());

    combat_resource.encounter = Some(trigger.event().encounter);

    combat_resource.current_turn = 0;

    combat_resource.given_experience = trigger.given_experience;

    let Ok(player_conviction) = convictions.get(player) else {
        return;
    };

    combat_convictions
        .snapshots
        .insert(player, player_conviction.clone());

    for e in enemy {
        let Ok(e_conviction) = convictions.get(*e) else {
            continue;
        };
        combat_convictions
            .snapshots
            .insert(*e, e_conviction.clone());
    }

    combat_resource.activate = true;

    commands.trigger(TurnStarted { entity: player });
    app_state.set(GameState::InCombat);
}

fn on_enter_combat_positions(
    trigger: On<EnterCombatEvent>,
    query_player: Query<&GodotNodeHandle, With<Player3DNode>>,
    query_encounter: Query<&GodotNodeHandle, With<EnemyEncounterNode>>,
    mut godot: GodotAccess,
) {
    let Ok(handle) = query_player.single() else {
        return;
    };

    let Some(mut body) = get_custom_character_body_3d(handle, &mut godot) else {
        return;
    };

    let Ok(encounter_handle) = query_encounter.get(trigger.event().encounter) else {
        return;
    };

    let Some(encounter_area) = get_custom_area_3d(encounter_handle, &mut godot) else {
        return;
    };

    let Some(position) = get_player_starting_position(&encounter_area) else {
        return;
    };

    let starting_position = position.get_global_position();

    body.set_global_position(starting_position);
}

fn on_next_turn(
    _trigger: On<NextTurn>,
    mut combat_resource: ResMut<CombatResource>,
    mut commands: Commands,
    query_alive: Query<&Alive>,
) {
    if !combat_resource.activate || combat_resource.turn_order.is_empty() {
        return;
    }

    let turn_count = combat_resource.turn_order.len();

    let Some(prev_entity) = combat_resource.current_entity() else {
        return;
    };
    for _ in 0..turn_count {
        combat_resource.next_turn();

        let Some(entity) = combat_resource.current_entity() else {
            return;
        };

        let is_alive = query_alive.get(entity).is_ok_and(|alive| alive.0);

        if is_alive {
            commands.trigger(NextTurnTransition { entity });
            commands.trigger(TickStatModifiers {
                entity: prev_entity,
            });
            return;
        }
    }
}

fn on_next_turn_transition(
    trigger: On<NextTurnTransition>,
    mut turn_transition: ResMut<TurnTransition>,
) {
    let next_entity = trigger.event().entity;

    turn_transition.pending_entity = Some(next_entity);
    turn_transition.timer = Some(Timer::from_seconds(2.0, TimerMode::Once));
}

fn update_turn_transition(
    mut turn_transition: ResMut<TurnTransition>,
    mut commands: Commands,
    time: Res<Time>,
) {
    let Some(timer) = turn_transition.timer.as_mut() else {
        return;
    };

    timer.tick(time.delta());

    if !timer.is_finished() {
        return;
    }

    let Some(entity) = turn_transition.pending_entity else {
        turn_transition.timer = None;
        return;
    };

    turn_transition.timer = None;
    commands.trigger(TurnStarted { entity });
    turn_transition.pending_entity = None;
}

fn on_died_in_combat(
    trigger: On<DiedInCombat>,
    combat_resource: ResMut<CombatResource>,
    alive_query: Query<&Alive>,
    mut commands: Commands,
) {
    let dead_entity = trigger.event().entity;

    if combat_resource.enemy.contains(&dead_entity) {
        godot_print!("Enemy died: {}", dead_entity);

        let all_enemies_dead = combat_resource
            .enemy
            .iter()
            .all(|entity| alive_query.get(*entity).is_ok_and(|alive| !alive.0));

        if all_enemies_dead {
            commands.trigger(EndCombat { win: true });
        }
    }

    if combat_resource.player == Some(dead_entity) {
        godot_print!("Player die");
        commands.trigger(EndCombat { win: false });
    }
}

#[allow(clippy::too_many_arguments)]
fn on_end_combat(
    trigger: On<EndCombat>,
    mut app_state: ResMut<NextState<GameState>>,
    mut commands: Commands,
    mut combat_resource: ResMut<CombatResource>,
    mut target: ResMut<CombatTarget>,
    mut combat_convictions: ResMut<CombatConvictionsBackup>,
    mut stat_modifiers: ResMut<ActiveStatsModifiers>,
    mut convictions: Query<&mut Convictions>,
) {
    if trigger.event().win {
        for enemy in &combat_resource.enemy {
            commands.entity(*enemy).despawn();
        }
        if let Some(encounter) = combat_resource.encounter {
            commands.entity(encounter).despawn();
        }
    } else if let Some(player) = combat_resource.player {
        commands.trigger(RespawnEvent {
            player: Some(player),
        });
    }

    let Some(player) = combat_resource.player else {
        return;
    };

    if trigger.event().win {
        commands.trigger(GainExperienceEvent {
            target: player,
            experience: combat_resource.given_experience,
        });
    }

    for (entity, original) in &combat_convictions.snapshots {
        if trigger.event().win && Some(*entity) != combat_resource.player {
            continue;
        }
        if let Ok(mut current) = convictions.get_mut(*entity) {
            *current = original.clone();
        }
    }

    commands.trigger(TurnStarted { entity: player });
    combat_resource.enemy.clear();
    combat_resource.player = None;
    combat_resource.activate = false;
    combat_resource.encounter = None;
    combat_resource.turn_order.clear();
    combat_resource.current_turn = 0;

    target.target = None;
    target.index = 0;

    combat_convictions.snapshots.clear();
    stat_modifiers.modifiers.clear();

    app_state.set(GameState::Ingame3D);
}

fn select_target(
    combat_resource: Res<CombatResource>,
    mut target: ResMut<CombatTarget>,
    mut godot: GodotAccess,
    query_alive: Query<&Alive>,
) {
    let alive_entities: Vec<Entity> = combat_resource
        .turn_order
        .iter()
        .filter(|entity| query_alive.get(**entity).is_ok_and(|alive| alive.0))
        .copied()
        .collect();

    if alive_entities.is_empty() {
        target.target = None;
        target.index = 0;
        return;
    }

    // if target.target.is_none() {
    //     let Some(first) = alive_entities.first().copied() else {
    //         return;
    //     };
    //
    //     target.target = Some(first);
    //     target.index = 0;
    //
    //     godot_print!(
    //         "Actual target: {:?}, actual index: {}",
    //         target.target,
    //         target.index
    //     );
    // }

    if let Some(index) = target
        .target
        .and_then(|entity| alive_entities.iter().position(|alive| *alive == entity))
    {
        target.index = index;
    } else {
        target.target = alive_entities.first().copied();
        target.index = 0;
        godot_print!("New target: {:?}, index: {}", target.target, target.index);
    }

    let input = godot.singleton::<Input>();

    if input.is_action_just_pressed("move_right") {
        let actual_index = (target.index + 1) % alive_entities.len();

        let Some(next_entity) = alive_entities.get(actual_index).copied() else {
            return;
        };

        target.target = Some(next_entity);
        target.index = actual_index;

        godot_print!(
            "Actual target: {:?}, actual index: {}",
            target.target,
            target.index
        );
    } else if input.is_action_just_pressed("move_left") {
        let actual_index = if target.index == 0 {
            alive_entities.len() - 1
        } else {
            target.index - 1
        };
        let Some(next_entity) = alive_entities.get(actual_index).copied() else {
            return;
        };

        target.target = Some(next_entity);
        target.index = actual_index;

        godot_print!(
            "Actual target: {:?}, actual index: {}",
            target.target,
            target.index
        );
    }
}

pub fn is_player_turn(combat_resource: Res<CombatResource>) -> bool {
    combat_resource
        .player
        .is_some_and(|player| combat_resource.current_entity() == Some(player))
}

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CombatResource>()
            .init_resource::<CombatTarget>()
            .init_resource::<TurnTransition>()
            .init_resource::<CombatConvictionsBackup>()
            .add_observer(on_died_in_combat)
            .add_observer(on_enter_combat)
            .add_observer(on_next_turn)
            .add_observer(on_end_combat)
            .add_observer(on_enter_combat_positions)
            .add_observer(on_next_turn_transition)
            .add_systems(
                Update,
                select_target.run_if(in_state(GameState::InCombat).and_then(is_player_turn)),
            )
            .add_systems(
                Update,
                update_turn_transition.run_if(in_state(GameState::InCombat)),
            );
    }
}
