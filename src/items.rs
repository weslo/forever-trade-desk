//! The items the app knows without an addon. The dashboard starts with some of them.

/// Their numbers and names. An item's number says which one it is, because two items can have the same name.
pub const BUILT_IN: [(u32, &str); 30] = [
    // Metals and stone
    (12360, "Arcanite Bar"),
    (12363, "Arcane Crystal"),
    (251291, "Heavy Thorium Bar"),
    (11371, "Dark Iron Bar"),
    // Herbs
    (13468, "Black Lotus"),
    (13463, "Dreamfoil"),
    (8846, "Gromsblood"),
    (248821, "Demonsage"),
    (248823, "Marefoil"),
    // Cloth and leather
    (14342, "Mooncloth"),
    (14047, "Runecloth"),
    (15407, "Cured Rugged Hide"),
    (15409, "Refined Deeprock Salt"),
    // Enchanting
    (20725, "Nexus Crystal"),
    (14344, "Large Brilliant Shard"),
    (16203, "Greater Eternal Essence"),
    (16204, "Illusion Dust"),
    // Flasks and potions
    (13510, "Flask of the Titans"),
    (13511, "Flask of Distilled Wisdom"),
    (13512, "Flask of Supreme Power"),
    (274274, "Flask of Natural Aggression"),
    (274275, "Flask of Natural Precision"),
    (13444, "Major Mana Potion"),
    (13446, "Major Healing Potion"),
    // Other
    (274030, "Malleable Essence of Nature"),
    (12811, "Righteous Orb"),
    (20520, "Dark Rune"),
    (12820, "Winterfall Firewater"),
    (252487, "Mystic Rugged Armor Kit"),
    (14155, "Mooncloth Bag"),
];

/// What an item is called until an addon says its name
pub fn name(item: u32) -> String {
    let built_in = BUILT_IN.iter().find(|(number, _)| *number == item);
    built_in.map_or_else(|| format!("Item {item}"), |(_, name)| (*name).to_owned())
}
