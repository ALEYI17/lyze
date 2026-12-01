use bevy::prelude::*;
use godot::global::godot_print;

use crate::{
    abilities::{
        definition::{AbilityEffect, AbilityId, calculate_effect_value},
        registry::AbilityRegistry,
    },
    characters::{
        components::{convictions::Convictions, stats::ActionPoint},
        inventories::abilities::AbilityInventory,
        player_3d::Player3DNode,
    },
    combat::attack::AttackDefinition,
    events::{damage::DamageEvent, heal::HealEvent, stat_modifier::StatModifierEvent},
    ui::hud::ReloadAbilityListEvent,
};

#[derive(Debug, Clone)]
pub enum AbilitySource {
    Player(AbilityId),
    Enemy(AttackDefinition),
}

#[derive(Event)]
pub struct AbilityEvent {
    pub ability: AbilitySource,
    pub source: Entity,
    pub target: Entity,
}

#[derive(Event)]
pub struct LearnAbilityEvent {
    pub ability: AbilityId,
    pub avaible_points: u32,
}

fn on_ability_event(
    trigger: On<AbilityEvent>,
    ability_registry: Res<AbilityRegistry>,
    query: Query<&Convictions>,
    mut query_player: Query<&mut ActionPoint, With<Player3DNode>>,
    mut commands: Commands,
) {
    // let Some(ability) = ability_registry.get(trigger.ability) else {
    //     return;
    // };

    let Ok(convictions) = query.get(trigger.source) else {
        return;
    };

    let Ok(target_convictions) = query.get(trigger.target) else {
        return;
    };

    let (effect, action_points_cost, ability_id) = match &trigger.ability {
        AbilitySource::Player(ability_id) => {
            let Some(ability) = ability_registry.get(*ability_id) else {
                return;
            };
            (
                &ability.effect,
                Some(ability.action_points),
                Some(ability_id),
            )
        }
        AbilitySource::Enemy(attack) => (&attack.effect, None, None),
    };

    let should_advance_turn = if let Some(cost) = action_points_cost {
        let Ok(mut action_points) = query_player.get_mut(trigger.source) else {
            return;
        };

        if action_points.0 < cost {
            return;
        }
        action_points.0 -= cost;
        godot_print!("Player actions points decrease to: {}", action_points.0);
        action_points.0 == 0
    } else {
        false
    };

    match &effect {
        AbilityEffect::Damage {
            base: _,
            scalings: _,
        } => {
            let damage = calculate_effect_value(effect, convictions, target_convictions);

            commands.trigger(DamageEvent {
                source: trigger.source,
                target: trigger.target,
                damage,
            });
        }
        AbilityEffect::Heal {
            base: _,
            scalings: _,
        } => {
            let heal = calculate_effect_value(effect, convictions, target_convictions);
            commands.trigger(HealEvent {
                source: trigger.source,
                target: trigger.target,
                heal,
            });
        }
        AbilityEffect::StatModifier {
            conviction,
            stat,
            modifier,
            turns,
        } => {
            let Some(id) = ability_id else {
                return;
            };
            commands.trigger(StatModifierEvent {
                target: trigger.target,
                conviction: *conviction,
                stat: *stat,
                modifier: modifier.clone(),
                turns: *turns,
                ability_id: *id,
            });
        }
    }

    if should_advance_turn {
        commands.trigger(crate::events::combat::NextTurn);
    }
}

fn on_learn_ability_event(
    trigger: On<LearnAbilityEvent>,
    mut ability_registry: ResMut<AbilityRegistry>,
    mut ability_inventory: ResMut<AbilityInventory>,
    mut commands: Commands,
) {
    godot_print!("get learn ability event");
    let Some(ability) = ability_registry.get_mut(trigger.ability) else {
        return;
    };

    if trigger.avaible_points >= ability.point_cost {
        ability_inventory.avaible_points -= ability.point_cost;
        ability.point_cost = 0;
        ability.learned = true;
        commands.trigger(ReloadAbilityListEvent);
    }
}

pub struct AbilitiesPlugin;

impl Plugin for AbilitiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_ability_event)
            .add_observer(on_learn_ability_event);
    }
}
