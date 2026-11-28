//! Data types shared with the frontend, mirroring `docs/EVENT_CONTRACT.md` exactly.
//! Field names are serialized as camelCase to match the TypeScript interfaces in the
//! contract; enum values are serialized as the lowercase / snake_case string literals
//! the contract specifies (e.g. `VariantTier::FossilTouched` -> `"fossil_touched"`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariantTier {
    #[serde(rename = "none")]
    None,
    Dewkissed,
    Stormborn,
    Eclipsed,
    Prismatic,
    FossilTouched,
    Void,
}

impl VariantTier {
    /// Human-readable tier name for log messages, e.g. "Fossil-touched".
    pub fn display_name(&self) -> &'static str {
        match self {
            VariantTier::None => "Normal",
            VariantTier::Dewkissed => "Dewkissed",
            VariantTier::Stormborn => "Stormborn",
            VariantTier::Eclipsed => "Eclipsed",
            VariantTier::Prismatic => "Prismatic",
            VariantTier::FossilTouched => "Fossil-touched",
            VariantTier::Void => "Void",
        }
    }

    /// Baseline odds string as quoted in the project brief, e.g. "1 in 10,000".
    pub fn odds_label(&self) -> &'static str {
        match self {
            VariantTier::None => "—",
            VariantTier::Dewkissed => "1 in 125",
            VariantTier::Stormborn => "1 in 625",
            VariantTier::Eclipsed => "1 in 3,125",
            VariantTier::Prismatic => "1 in 6,250",
            VariantTier::FossilTouched => "1 in 12,500",
            VariantTier::Void => "1 in 62,500",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunMode {
    Classic,
    Chaos,
    Custom,
}

impl Default for RunMode {
    fn default() -> Self {
        RunMode::Classic
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomRunRules {
    pub one_encounter_per_area: bool,
    pub permadeath: bool,
    pub level_cap: bool,
}

impl Default for CustomRunRules {
    fn default() -> Self {
        CustomRunRules {
            one_encounter_per_area: true,
            permadeath: true,
            level_cap: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSetup {
    pub mode: RunMode,
    pub custom_rules: CustomRunRules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiveSource {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "retroarch")]
    RetroArch,
    #[serde(rename = "embedded")]
    Embedded,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    pub run_number: u32,
    pub mode: RunMode,
    pub source: LiveSource,
    pub started: bool,
    pub heat_level: u32,
    pub timer_seconds: u64,
    pub currency: u64,
    pub is_golden_run: bool,
    /// Whether the currently selected source can read the running game.
    /// `source` identifies the source; the timer advances only for a started
    /// run while this is true.
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStartResult {
    pub run: RunState,
    pub setup: RunSetup,
    pub rules: ActiveRules,
    pub area: AreaState,
    pub log: Vec<LogEntry>,
}

#[cfg(test)]
mod tests {
    use super::LiveSource;

    #[test]
    fn live_source_serializes_to_frontend_contract_values() {
        assert_eq!(
            serde_json::to_string(&LiveSource::None).unwrap(),
            "\"none\""
        );
        assert_eq!(
            serde_json::to_string(&LiveSource::RetroArch).unwrap(),
            "\"retroarch\""
        );
        assert_eq!(
            serde_json::to_string(&LiveSource::Embedded).unwrap(),
            "\"embedded\""
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotStatus {
    Alive,
    Dead,
    Empty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamSlot {
    pub slot_index: u8,
    pub species: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    pub level: u32,
    pub hp_current: i32,
    pub hp_max: i32,
    pub status: SlotStatus,
    pub variant_tier: VariantTier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CardRarity {
    Common,
    Rare,
    Legendary,
    Golden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CardKind {
    Blessing,
    Curse,
    Gamble,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub name: String,
    pub description: String,
    pub rarity: CardRarity,
    pub kind: CardKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveRules {
    pub drafted_cards: Vec<Card>,
    pub level_cap: u32,
    pub strikes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteEvent {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaState {
    pub area_name: String,
    pub encounter_used: bool,
    pub active_event: Option<RouteEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogKind {
    Catch,
    Badge,
    Death,
    Event,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: String,
    pub message: String,
    pub kind: LogKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantReveal {
    pub tier: VariantTier,
    pub odds: String,
    pub species: String,
    pub slot_index: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftChoice {
    pub cards: Vec<Card>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WarningSeverity {
    Notice,
    Freeze,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleWarning {
    pub message: String,
    pub severity: WarningSeverity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VaultCardBorder {
    Normal,
    Gold,
    Cracked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultCard {
    pub run_number: u32,
    pub bordered: VaultCardBorder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub final_team: Vec<TeamSlot>,
    pub highlights: Vec<LogEntry>,
    pub currency_earned: u64,
    pub vault_card: VaultCard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantFound {
    pub tier: VariantTier,
    pub species: String,
    pub found_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlock {
    pub id: String,
    pub name: String,
    pub cost: u64,
    pub unlocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Records {
    pub rarest_find: String,
    pub luckiest_run: String,
    pub longest_dry_streak: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultData {
    pub variants_found: Vec<VariantFound>,
    pub run_cards: Vec<VaultCard>,
    pub unlocks: Vec<Unlock>,
    pub records: Records,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftResolved {
    pub picked_card_id: String,
}
