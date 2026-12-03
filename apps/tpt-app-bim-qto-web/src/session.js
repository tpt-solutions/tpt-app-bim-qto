// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * The one sign-in state for the app. Token storage belongs to auth.js; this module connects it to
 * the takeoff client, so no second copy of the token exists.
 */
import { createAuth } from "./auth.js";
import { useToken } from "./takeoff-api.js";

export const auth = createAuth();

useToken(
  () => auth.getToken(),
  () => auth.signOut(),
);
