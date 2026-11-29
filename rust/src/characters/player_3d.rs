use bevy::prelude::*;
use godot::classes::{Input, class_macros::private::virtuals::ZipReader::GString};
use godot_bevy::prelude::*;

use crate::{
    characters::{
        components::{
            convictions::{Convictions, from_godot_conviction},
            identity::{Name, from_godot_string},
            progression::{Experience, Level},
            state::Alive,
            stats::{
                ActionPoint, Damage, Gravity, Health, JumpVelocity, MaxActionPoint, MaxHealth,
                Speed,
            },
        },
        helpers::sprite::{get_sprite, set_shader_false, set_shader_true},
    },
    events::{
        combat::{CombatResource, CombatTarget, TurnStarted},
        damage::Die,
    },
    godot_utils::nodes::get_custom_character_body_3d,
    state::GameState,
};

use godot::classes::class_macros::private::virtuals::ZipReader::Vector2;

#[derive(Component, GodotNode, Default)]
#[gdbevy(base = CharacterBody3D, class_name = Player3D)]
#[gdbevy(
    require(character_name:Name, as = GString, with = from_godot_string ,default = GString::from("Player")),
    require(speed: Speed, as = f32, default = 10.0),
    require(jump_velocity: JumpVelocity, as = f32, default = 20.0),
    require(player_gravity: Gravity, as = f32, default = 98.0),
    require(health: Health, as = f32, default = 50.0),
    require(max_health: MaxHealth, as = f32, default = 50.0),
    require(damage: Damage, as = f32, default = 15.0),
    require(alive: Alive, as = bool, default = true),
    require(level: Level , as = u32, default = 1),
    require(experience: Experience , as = u32, default = 0),
    require(action_points: ActionPoint , as = u32, default = 4),
    require(max_action_points: MaxActionPoint , as = u32, default = 4),
    require(convictions: Convictions {
        aeternum(
            as = Vector2,
            with = from_godot_conviction,
            default = Vector2::new(1.0, 1.0)
        ),
        alligatio(
            as = Vector2,
            with = from_godot_conviction,
            default = Vector2::new(1.0, 1.0)
        ),
        ananke(
            as = Vector2,
            with = from_godot_conviction,
            default = Vector2::new(1.0, 1.0)
        ),
        sekhem(
            as = Vector2,
            with = from_godot_conviction,
            default = Vector2::new(1.0, 1.0)
        ),
        ataraxia(
            as = Vector2,
            with = from_godot_conviction,
            default = Vector2::new(1.0, 1.0)
        )
    }),
)]
pub struct Player3DNode;

fn move_player_3d_node(
    query: Query<(&GodotNodeHandle, &Speed, &JumpVelocity, &Gravity, &Alive), With<Player3DNode>>,
    mut godot: GodotAccess,
    time: Res<Time>,
) {
    let Ok((node_handle, speed, jump_velocity, gravity, alive)) = query.single() else {
        return;
    };

    let Some(mut body) = get_custom_character_body_3d(node_handle, &mut godot) else {
        return;
    };

    if !alive.0 {
        return;
    }

    let input = godot.singleton::<Input>();

    let mut direction = 0.0;

    let mut direction_z = 0.0;

    let mut velocity = body.get_velocity();

    if input.is_action_pressed("move_right") {
        direction += 1.0;
    }

    if input.is_action_pressed("move_left") {
        direction -= 1.0;
    }

    if input.is_action_pressed("move_forward") {
        direction_z -= 1.0;
    }

    if input.is_action_pressed("move_backward") {
        direction_z += 1.0;
    }

    if !body.is_on_floor() {
        velocity.y -= gravity.0 * time.delta_secs();
    }

    if body.is_on_floor() && input.is_action_just_pressed("jump") {
        velocity.y = jump_velocity.0;
    }

    velocity.x = direction * speed.0;
    velocity.z = direction_z * speed.0;

    body.set_velocity(velocity);

    body.move_and_slide();
}

fn on_die_player(
    trigger: On<Die>,
    query: Query<&GodotNodeHandle, With<Player3DNode>>,
    mut godot: GodotAccess,
) {
    let Ok(handle) = query.get(trigger.entity) else {
        return;
    };

    let Some(mut body) = get_custom_character_body_3d(handle, &mut godot) else {
        return;
    };

    body.set_visible(false);
}

fn on_turn_started_player(
    trigger: On<TurnStarted>,
    mut player_query: Query<(&mut ActionPoint, &MaxActionPoint), With<Player3DNode>>,
) {
    let Ok((mut action_points, max_action_points)) = player_query.get_mut(trigger.entity) else {
        return;
    };

    action_points.0 = max_action_points.0;
}

fn is_target(
    target: Res<CombatTarget>,
    query: Query<(Entity, &GodotNodeHandle), With<Player3DNode>>,
    mut godot: GodotAccess,
    combat: Res<CombatResource>,
) {
    let Ok((entity, handle)) = query.single() else {
        return;
    };

    let Some(target) = target.target else {
        return;
    };

    let Some(body) = get_custom_character_body_3d(handle, &mut godot) else {
        return;
    };

    let Some(mut sprite) = get_sprite(&body) else {
        return;
    };

    let Some(current_entity) = combat.current_entity() else {
        return;
    };

    let Some(player) = combat.player else {
        return;
    };

    let is_player_turn = current_entity == player;

    let is_selected = is_player_turn && entity == target;

    if is_selected {
        set_shader_true(&mut sprite);
    } else {
        set_shader_false(&mut sprite);
    }
}

pub struct Player3DPlugin;

impl Plugin for Player3DPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            move_player_3d_node.run_if(in_state(GameState::Ingame3D)),
        )
        .add_systems(Update, is_target.run_if(in_state(GameState::InCombat)))
        .add_observer(on_die_player)
        .add_observer(on_turn_started_player);
    }
}
