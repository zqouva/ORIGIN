// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: dual forum system (imageboard + regular forums) & role/notification rules
// @purpose: separate mod types, restrict broadcast notifications to dev/admin/owner
// @timestamp: 2026-12-08

// [`roles_and_notifications`]
export const ROLES = {
  owner: { label: "Owner", badge: "## Owner", canBroadcast: true },
  admin: { label: "Admin", badge: "## Admin", canBroadcast: true },
  dev: { label: "Dev", badge: "## Dev", canBroadcast: true },
  global_mod: { label: "Global Mod", badge: "# G-Mod", canBroadcast: false },
  board_mod: { label: "Board Mod", badge: "# B-Mod", canBroadcast: false },
  janitor: { label: "Janitor", badge: "# Janitor", canBroadcast: false },
  anon: { label: "Anonymous", badge: "", canBroadcast: false },
};

export function shouldNotifyAll(authorRole) {
  return Boolean(ROLES[authorRole]?.canBroadcast);
}

// [`forum_boards`]
export const FORUM_CATALOG = {
  imageboards: [
    { slug: "/o/", name: "Oekaki & Art", desc: "paintings, redlines, speedpaints" },
    { slug: "/g/", name: "Tech & Math", desc: "viscera, rust, mse, shaders" },
    { slug: "/b/", name: "Random", desc: "anon shitposting & experiments" },
  ],
  regular: [
    {
      category: "General",
      subcategories: ["Announcements", "Introductions", "Off-Topic"],
    },
    {
      category: "VISCERA Engine",
      subcategories: ["Architecture", "Bug Reports", "Benchmarks"],
    },
    {
      category: "Critique & Help",
      subcategories: ["Anatomy & Form", "Lighting & Color"],
    },
  ],
};

export function formatGreentext(text) {
  return text
    .split("\n")
    .map((line) => {
      if (line.startsWith(">>")) return `<span class="quote-link">${line}</span>`;
      if (line.startsWith(">")) return `<span class="greentext">${line}</span>`;
      return line;
    })
    .join("<br/>");
}
