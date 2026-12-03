// SPDX-License-Identifier: MIT OR Apache-2.0
import { ApiError } from "./api.js";

/**
 * A short, user-facing text for an error from the API client or the network.
 * @param {unknown} err
 */
export function messageFor(err) {
  if (err instanceof ApiError) {
    if (err.status === 401) return "Your session has ended. Sign in again.";
    if (err.status === 403) return "You do not have access to that.";
    if (err.status === 404) return "Not found. It may have been removed.";
    return err.message;
  }
  return "The server could not be reached. Check your connection and try again.";
}
