import type {
  DiagnosticsSnapshot,
  DoctorResponse,
  ExplainConfigResponse,
  LeakTestResponse,
  NodeStatus,
  NetApiClient,
} from "./api";
import type { AppState } from "./state";
import { latestPaths } from "./state";

export type CheckSeverity = "ok" | "notice" | "action";

export interface ConnectionCheckItem {
  id: string;
  severity: CheckSeverity;
  detailKey: string;
  args: Record<string, string | number>;
  route?: string;
}

export interface ConnectionCheckResult {
  ranAtMs: number;
  items: ConnectionCheckItem[];
  actions: number;
  notices: number;
}

function settlementValue<T>(result: PromiseSettledResult<T>): T | null {
  return result.status === "fulfilled" ? result.value : null;
}

/**
 * Aggregates existing read-only diagnostics into a human-oriented checklist.
 * It never changes configuration, host networking, or daemon state.
 */
export async function runConnectionCheck(
  client: NetApiClient,
  state: AppState,
): Promise<ConnectionCheckResult> {
  const [statusResult, explainResult, doctorResult, leakResult, diagnosticsResult] =
    await Promise.allSettled([
      client.getNodeStatus(),
      client.explainConfig(),
      client.doctor(false),
      client.leakTest(),
      client.diagnostics(),
    ]);

  const status = settlementValue<NodeStatus>(statusResult);
  const explain = settlementValue<ExplainConfigResponse>(explainResult);
  const doctor = settlementValue<DoctorResponse>(doctorResult);
  const leak = settlementValue<LeakTestResponse>(leakResult);
  const diagnostics = settlementValue<DiagnosticsSnapshot>(diagnosticsResult);

  const items: ConnectionCheckItem[] = [];

  if (!status) {
    items.push({
      id: "status",
      severity: "action",
      detailKey: "check-status-failed",
      args: {},
      route: "diagnostics",
    });
  } else {
    const suiteState = status.suite_state.toLowerCase();
    const suiteOk = suiteState === "active" || suiteState === "ok";
    items.push({
      id: "suite",
      severity: suiteOk ? "ok" : "action",
      detailKey: suiteOk ? "check-suite-ok" : "check-suite-action",
      args: { state: status.suite_state, suite: status.suite_id },
      route: "policy",
    });
    items.push({
      id: "duty-cycle",
      severity: status.duty_cycle_compliant ? "ok" : "action",
      detailKey: status.duty_cycle_compliant
        ? "check-duty-cycle-ok"
        : "check-duty-cycle-action",
      args: { utilization: Math.round(status.airtime_utilization_permille / 10) },
      route: "network",
    });
  }

  if (!doctor) {
    items.push({
      id: "doctor",
      severity: "notice",
      detailKey: "check-doctor-unavailable",
      args: {},
      route: "diagnostics",
    });
  } else {
    items.push({
      id: "doctor",
      severity: doctor.healthy ? "ok" : "action",
      detailKey: doctor.healthy ? "check-doctor-ok" : "check-doctor-action",
      args: {
        restored: doctor.restored_from_journal ? 1 : 0,
      },
      route: "diagnostics",
    });
  }

  if (!leak) {
    items.push({
      id: "leak-test",
      severity: "notice",
      detailKey: "check-leak-unavailable",
      args: {},
      route: "diagnostics",
    });
  } else {
    const failed = leak.checks.filter((check) => !check.passed).map((check) => check.name);
    items.push({
      id: "leak-test",
      severity: leak.passed ? "ok" : "action",
      detailKey: leak.passed ? "check-leak-ok" : "check-leak-action",
      args: {
        failed: failed.length > 0 ? failed.join(", ") : "unknown",
        passed: leak.checks.length - failed.length,
        total: leak.checks.length,
      },
      route: "diagnostics",
    });
  }

  if (status) {
    const paths = latestPaths(state);
    if (status.active_peers === 0) {
      items.push({
        id: "peers",
        severity: "notice",
        detailKey: "check-peers-empty",
        args: { count: status.active_peers },
        route: "peers-requests",
      });
    } else if (paths.length === 0) {
      items.push({
        id: "peers",
        severity: "notice",
        detailKey: "check-path-empty",
        args: { count: status.active_peers },
        route: "peers-requests",
      });
    } else {
      const direct = paths.filter((path) => path.kind === "direct").length;
      const relay = paths.filter((path) => path.kind === "relay").length;
      items.push({
        id: "peers",
        severity: "ok",
        detailKey: "check-peers-ok",
        args: { count: status.active_peers, direct, relay },
        route: "overview",
      });
    }
  }

  const telemetryActive =
    diagnostics?.telemetry_consent?.active === true ||
    diagnostics?.service?.telemetry_enabled === true;
  items.push({
    id: "telemetry",
    severity: telemetryActive ? "notice" : "ok",
    detailKey: telemetryActive ? "check-telemetry-on" : "check-telemetry-off",
    args: {},
    route: "diagnostics",
  });

  const routingProfile =
    explain?.entries.find((entry) => entry.key === "routing.default_profile")?.value ??
    status?.preset ??
    "unknown";
  items.push({
    id: "routing",
    severity: "ok",
    detailKey: "check-routing",
    args: { profile: routingProfile },
    route: "connect",
  });

  const actions = items.filter((item) => item.severity === "action").length;
  const notices = items.filter((item) => item.severity === "notice").length;
  return { ranAtMs: Date.now(), items, actions, notices };
}
