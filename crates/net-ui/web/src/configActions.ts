// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
import type { ApplyConfigResponse } from "./api";
import { loadState } from "./state";
import { workspaceIdempotencyKey } from "./workspace";
import type { ViewContext } from "./views";

/**
 * Applies a desired TOML patch directly using the daemon's current generation.
 * The daemon still validates and atomically evaluates the patch; the UI does
 * not require a separate plan/review/confirm round-trip.
 */
export async function applyDesiredConfig(
  ctx: ViewContext,
  desiredToml: string,
  keyPrefix = "apply",
): Promise<ApplyConfigResponse> {
  const { state, client, i18n } = ctx;
  if (!state.status) throw new Error(i18n.t("loading"));
  const expectedGeneration = state.status.generation;
  const response = await client.applyConfig(
    expectedGeneration,
    desiredToml,
    workspaceIdempotencyKey(`config-${keyPrefix}`),
  );
  state.lastOperation = response.operation;
  state.plan = null;
  state.plannedToml = "";
  state.planSource = null;
  state.settingsDraft = {};
  state.confirmGates.networkApply = false;
  state.confirmGates.connectApply = false;
  await loadState(client, state);
  state.status.generation = response.generation;
  return response;
}
