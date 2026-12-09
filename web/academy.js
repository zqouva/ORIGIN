// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: duolingo-clone style learning engine (units, lessons, challenges, hearts, xp)
// @purpose: interactive origin, ml/math, and profile css courses
// @timestamp: 2026-12-08

// [`duolingo_state`]
export const INITIAL_PROGRESS = {
  hearts: 5,
  points: 0,
  streak: 1,
  activeCourseId: "origin-core",
  completedLessons: [],
};

// [`courses_units_challenges`]
export const COURSES = [
  {
    id: "origin-core",
    title: "ORIGIN & VISCERA",
    units: [
      {
        id: "u1",
        title: "Unit 1: Constructive Foundations",
        lessons: [
          {
            id: "l1",
            title: "COUs & RSA",
            challenges: [
              {
                type: "SELECT",
                question: "What are the 5 parts of a Constructive Operation Unit (COU)?",
                options: ["(I, O, F, V, E)", "(W, X, B, Y, Z)", "(R, G, B, A, D)"],
                correctIndex: 0,
              },
              {
                type: "ASSIST",
                question: "Which pigment model does MSE use instead of RGB averaging?",
                options: ["Kubelka-Munk", "Perlin Noise", "Gaussian Blur"],
                correctIndex: 0,
              },
            ],
          },
        ],
      },
    ],
  },
  {
    id: "profile-css",
    title: "Profile CSS Studio",
    units: [
      {
        id: "u-css-1",
        title: "Unit 1: Tokyo Night & Cards",
        lessons: [
          {
            id: "l-css-1",
            title: "Customizing .profile-card",
            challenges: [
              {
                type: "SELECT",
                question: "Which CSS variable sets the Tokyo Night pink accent?",
                options: ["--accent: #ff79c6;", "--bg: #000000;", "--font: serif;"],
                correctIndex: 0,
              },
            ],
          },
        ],
      },
    ],
  },
];

export function submitChallenge(progress, challenge, selectedIndex) {
  const correct = selectedIndex === challenge.correctIndex;
  return {
    ...progress,
    hearts: correct ? progress.hearts : Math.max(0, progress.hearts - 1),
    points: correct ? progress.points + 10 : progress.points,
    correct,
  };
}
