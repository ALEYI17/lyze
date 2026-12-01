use std::collections::HashMap;

use bevy::prelude::*;

use crate::{
    abilities::definition::{AbilityId, ConvictionType, ModifierType},
    characters::components::convictions::{ConvictionStats, Convictions},
    events::combat::CombatConvictionsBackup,
};

#[derive(Resource, Default)]
pub struct ActiveStatsModifiers {
    pub modifiers: HashMap<(Entity, AbilityId), ActiveStatModifier>,
}

pub struct ActiveStatModifier {
    pub conviction: ConvictionType,
    pub stats: ConvictionStats,
    pub modifier: ModifierType,
    pub remaining_turns: u32,
}

#[derive(Event)]
pub struct StatModifierEvent {
    pub target: Entity,
    pub conviction: ConvictionType,
    pub stat: ConvictionStats,
    pub modifier: ModifierType,
    pub ability_id: AbilityId,
    pub turns: u32,
}

#[derive(Event)]
pub struct TickStatModifiers {
    pub entity: Entity,
}

fn recalculate_convictions(
    target: Entity,
    base: &Convictions,
    active_modifiers: &ActiveStatsModifiers,
) -> Convictions {
    let mut effective = base.clone();

    for ((effect_target, _ability_id), active) in &active_modifiers.modifiers {
        if *effect_target != target {
            continue;
        }

        let stats = effective.get_mut(active.conviction);
        let sign = match &active.modifier {
            ModifierType::Buff => 1.0,
            ModifierType::Debuff => -1.0,
        };

        stats.attack += sign * active.stats.attack;
        stats.defense += sign * active.stats.defense;
    }

    for conviction in [
        ConvictionType::Aeternum,
        ConvictionType::Alligatio,
        ConvictionType::Ananke,
        ConvictionType::Sekhem,
        ConvictionType::Ataraxia,
    ] {
        let stats = effective.get_mut(conviction);
        stats.attack = stats.attack.max(0.0);
        stats.defense = stats.defense.max(0.0);
    }

    effective
}

fn on_stat_modifier_event(
    trigger: On<StatModifierEvent>,
    mut query_target: Query<&mut Convictions>,
    mut stat_modifier: ResMut<ActiveStatsModifiers>,
    combat_convictions: Res<CombatConvictionsBackup>,
) {
    let Ok(mut convictions) = query_target.get_mut(trigger.target) else {
        return;
    };

    let Some(base) = combat_convictions.snapshots.get(&trigger.target) else {
        return;
    };

    let modifier = ActiveStatModifier {
        remaining_turns: trigger.turns,
        conviction: trigger.conviction,
        stats: trigger.stat,
        modifier: trigger.modifier.clone(),
    };
    let key = (trigger.target, trigger.ability_id);

    match stat_modifier.modifiers.entry(key) {
        std::collections::hash_map::Entry::Occupied(mut entry) => {
            entry.get_mut().remaining_turns = trigger.turns;
            return;
        }
        std::collections::hash_map::Entry::Vacant(entry) => {
            entry.insert(modifier);
        }
    }

    *convictions = recalculate_convictions(trigger.target, base, &stat_modifier)
}

fn on_tick_stat_modifiers(
    trigger: On<TickStatModifiers>,
    mut stat_modifiers: ResMut<ActiveStatsModifiers>,
    combat_convictions: Res<CombatConvictionsBackup>,
    mut query_convictions: Query<&mut Convictions>,
) {
    let mut expired: Vec<(Entity, AbilityId)> = Vec::new();
    for ((target, ability_id), active) in &mut stat_modifiers.modifiers {
        if *target != trigger.entity {
            continue;
        }

        active.remaining_turns = active.remaining_turns.saturating_sub(1);
        if active.remaining_turns == 0 {
            expired.push((*target, *ability_id));
        }
    }

    for key in &expired {
        stat_modifiers.modifiers.remove(key);
    }

    if expired.is_empty() {
        return;
    }
    let Some(base) = combat_convictions.snapshots.get(&trigger.entity) else {
        return;
    };

    let Ok(mut current) = query_convictions.get_mut(trigger.entity) else {
        return;
    };

    *current = recalculate_convictions(trigger.entity, base, &stat_modifiers);
}
pub struct StatModifierPlugin;

impl Plugin for StatModifierPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveStatsModifiers>()
            .add_observer(on_stat_modifier_event)
            .add_observer(on_tick_stat_modifiers);
    }
}
