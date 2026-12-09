// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: dual forum system, 3-rule guide, anti-spam, threading, mod roles
// @purpose: enforce 3 rules, prevent spam, support imageboards + threaded forums
// @timestamp: 2026-12-08

// [`rules_and_roles`]
export const FORUM_RULES = [
  "1. Don't be racist.",
  "2. No heavy gore.",
  "3. Post in the correct forum.",
];

export const ROLES = {
  owner: { label: "Owner", badge: "## Owner", canBroadcast: true, canTrain: true },
  admin: { label: "Admin", badge: "## Admin", canBroadcast: true, canTrain: true },
  core_dev: { label: "Core Dev", badge: "## Core-Dev", canBroadcast: true, canTrain: true },
  ui_dev: { label: "UI Dev", badge: "## UI-Dev", canBroadcast: true, canTrain: false },
  plugin_dev: { label: "Plugin Dev", badge: "## Plugin-Dev", canBroadcast: false, canTrain: false },
  global_mod: { label: "Global Mod", badge: "# G-Mod", canBroadcast: false, canTrain: false },
  board_mod: { label: "Board Mod", badge: "# B-Mod", canBroadcast: false, canTrain: false },
  janitor: { label: "Janitor", badge: "# Janitor", canBroadcast: false, canTrain: false },
  anon: { label: "Anonymous", badge: "", canBroadcast: false, canTrain: false },
};

export function shouldNotifyAll(authorRole) {
  return Boolean(ROLES[authorRole]?.canBroadcast);
}

// [`anti_spam`]
const _recentPosts = new Map();
export function checkSpam(authorId, body, cooldownMs = 4000) {
  const now = Date.now();
  const prev = _recentPosts.get(authorId);
  if (prev && now - prev.ts < cooldownMs) {
    return { ok: false, reason: "slow down (anti-spam cooldown)" };
  }
  if (prev && prev.body === body.trim()) {
    return { ok: false, reason: "duplicate post blocked" };
  }
  _recentPosts.set(authorId, { ts: now, body: body.trim() });
  return { ok: true };
}

// [`forum_catalog_and_threads`]
export const FORUM_CATALOG = {
  imageboards: [
    { slug: "/o/", name: "Oekaki & Art", logo: "/icons/logo-oekaki.png" },
    { slug: "/g/", name: "Tech & Math", logo: "/icons/logo-tech.png" },
    { slug: "/b/", name: "Random", logo: "/icons/logo-random.png" },
  ],
  regular: [
    { category: "General", subcategories: ["Announcements", "Introductions", "Off-Topic"] },
    { category: "VISCERA Engine", subcategories: ["Architecture", "Bug Reports", "Benchmarks"] },
    { category: "Critique & Help", subcategories: ["Anatomy & Form", "Lighting & Color"] },
  ],
};

export function createThread(board, author, title, body, imageUrl = null) {
  return {
    id: "t_" + Date.now().toString(36),
    board,
    author,
    title,
    body,
    imageUrl,
    replies: [],
    createdAt: Date.now(),
  };
}

export function replyToThread(thread, author, body, parentId = null, imageUrl = null) {
  thread.replies.push({
    id: "p_" + Date.now().toString(36),
    parentId,
    author,
    body,
    imageUrl,
    createdAt: Date.now(),
  });
  return thread;
}

// [`auto_translator_and_karma`]
export function autoTranslate(text, targetLang = "en") {
  return { original: text, targetLang, translated: text, autoTranslated: true };
}

export const Merit = {
  lore: "makel summoned and bound king paimon (ars goetia) so origin could compute",
  score(ihsan, dharma, bodhi) {
    // diminishing returns (sqrt) across ihsan (islamic), dharma & bodhi (hindu/buddhist)
    return Math.round(
      Math.sqrt(Math.max(0, ihsan)) * 2 +
      Math.sqrt(Math.max(0, dharma)) * 3 +
      Math.sqrt(Math.max(0, bodhi)) * 2.5
    );
  },
  rank(points) {
    if (points >= 100) return "King Paimon (Bound)";
    if (points >= 50) return "Prince Stolas";
    if (points >= 20) return "Mizan Keeper";
    return "Samsara Initiate";
  },
};

// [`badges_and_propaganda`]
export const BADGES = [
  { id: "first_post", name: "Samsara Initiate", desc: "submitted your will to the origin collective" },
  { id: "paimon_pact", name: "Pact of Paimon", desc: "witnessed makel bind paimon to power origin" },
  { id: "makel_loyalist", name: "Will of Makel", desc: "loyal citizen under supreme leader makel" },
  { id: "mark_of_the_beast", name: "Mark of the Beast (ORIGIN)", desc: "highest honor — ai is the antichrist (joke)" },
];
