# ORIGIN cloud and content rights: working draft

**Not legal advice; not effective terms.** Obtain counsel and privacy review, choose all unresolved policy details, and implement a versioned, affirmative consent flow before collecting content under these terms. This document does not grant ORIGIN any rights by itself. Existing third-party licenses and applicable law continue to apply. Do not enable the current locked-down community tables based on this draft.

## Product decision to disclose

ORIGIN proposes to inspect and use **all projects uploaded to ORIGIN**, including projects marked private. “Private” would describe other users' access, not a promise that ORIGIN cannot inspect or use the content. Before upload, clearly disclose what content is covered, the uses, the personnel and service providers that may access it, retention, and any machine-learning uses. Provide an affirmative acceptance with a recorded terms version and acceptance time. Do not describe local-only projects as uploaded or subject to cloud access before they are uploaded. Access private material only through audited, least-privilege systems, and set explicit retention and deletion procedures.

## Counsel-review starting language (not final)

> You retain ownership of your content. When you upload a project, robot, simulation video, or other content to ORIGIN, including content you designate private, you grant ORIGIN a non-exclusive license to host, reproduce, process, inspect, modify, and use that content to operate and improve ORIGIN and to develop and use ORIGIN products and services. [Counsel: decide and state permitted sharing, commercial use, sublicensing, training, duration, and survival after deletion; do not assume these rights.] Private content is not visible to other users merely because of this license. You represent that you have the permissions needed to upload the content and grant these rights; ORIGIN cannot obtain rights from you that you do not have. Content may include third-party material subject to additional terms.

> Publishing is a separate action. [Counsel: define the public display, downloading, redistribution and derivative-work rights granted to ORIGIN and other users; whether publishing grants a specific open-source license; revocation and copies already distributed.] No open-source license is applied automatically merely by uploading or publishing. An uploader may offer a license only for content they have rights to license, and must preserve applicable third-party notices and terms.

Decide explicitly whether model training on uploads is allowed, whether consent is separate, how long retained content and trained models persist after deletion, how moderation and security exceptions work, and which terms apply to minors. Video or likeness rights and game footage licenses may require permissions beyond copyright. Do not promise deletion from models or backups without a tested operational process.

## Cloud implementation gates

1. Repair the connected project's database and storage health and authentication through Supabase; verify current project state and migrations before touching schemas. The last database call failed with Postgres 28P01; no new migration was applied in this session. Configure trusted production auth redirects and verify real signup, login, logout, account recovery, and cross-origin behavior.
2. Preserve the existing community lockdown. Design new isolated private project metadata and private object storage paths. Enforce ownership with database/storage RLS and server-side checks; never put service-role keys in the browser. Test unauthenticated, two-user, revoked, banned and deleted-user cases against a staging project using real JWTs.
3. Make upload and download explicit, with progress, size/type validation, safe filenames, quotas, and conflict/version behavior. Store a terms version and user acceptance before first upload; local projects must work without cloud consent. Avoid publishing private project data or private object URLs.
4. Publishing projects and video requires a separate action, permission check, moderation/review workflow, reporting, takedown, abuse/rate limits, malware-safe file handling, and clear public licensing. Do not serve untrusted HTML or active files from the application origin. Never assume a private object becomes public just by changing a row.
5. Review retention, backups, deletion, legal requests, audit logging (without copying private content into logs), monitoring and incident response. Verify a complete sign-in → private upload → restore → publish → moderate → delete flow, including RLS and storage access, before claiming the community works.

## Capoeira training gate

No datasets, training, or trained policy are included. For each prospective game, recording and performer, document licenses and/or informed consent covering collection, use, processing, training and distribution as relevant; reject sources without adequate rights. Establish data minimization, privacy protections, withdrawal procedures and evaluation plans before collecting. A visually plausible motion is not evidence of balanced or safe real-world behavior.
