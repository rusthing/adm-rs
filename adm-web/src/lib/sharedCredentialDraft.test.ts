import { describe, expect, it } from "vitest";
import {
  nextSharedBaselineTransition,
  sharedBaselineKey,
} from "./sharedCredentialDraft";

const v1 = { id: "10", version: "1" };
const v2 = { id: "10", version: "2" };

describe("shared username draft and baseline transitions", () => {
  it("initializes a newly opened app", () => {
    expect(
      nextSharedBaselineTransition(
        {
          appId: "21",
          initializedAppId: null,
          usernameDirty: false,
          baseline: null,
          appliedBaselineKey: "",
        },
        v1,
      ),
    ).toMatchObject({ kind: "first-init", baseline: v1 });
  });

  it("accepts a background version when username is untouched", () => {
    expect(
      nextSharedBaselineTransition(
        {
          appId: "21",
          initializedAppId: "21",
          usernameDirty: false,
          baseline: v1,
          appliedBaselineKey: sharedBaselineKey(v1),
        },
        v2,
      ),
    ).toMatchObject({ kind: "accept", baseline: v2 });
  });

  it("does not silently advance baseline when username draft is dirty", () => {
    expect(
      nextSharedBaselineTransition(
        {
          appId: "21",
          initializedAppId: "21",
          usernameDirty: true,
          baseline: v1,
          appliedBaselineKey: sharedBaselineKey(v1),
        },
        v2,
      ),
    ).toMatchObject({ kind: "draft-conflict" });
  });

  it("preserves a dirty draft when an initially missing baseline becomes valid", () => {
    expect(
      nextSharedBaselineTransition(
        {
          appId: "21",
          initializedAppId: "21",
          usernameDirty: true,
          baseline: null,
          appliedBaselineKey: "",
        },
        v1,
      ),
    ).toMatchObject({ kind: "draft-conflict", baselineKey: "10:1" });
  });

  it("fails closed if a refetch omits the baseline", () => {
    expect(
      nextSharedBaselineTransition(
        {
          appId: "21",
          initializedAppId: "21",
          usernameDirty: false,
          baseline: v1,
          appliedBaselineKey: sharedBaselineKey(v1),
        },
        null,
      ),
    ).toMatchObject({ kind: "accept", baseline: null });

    expect(
      nextSharedBaselineTransition(
        {
          appId: "21",
          initializedAppId: "21",
          usernameDirty: true,
          baseline: v1,
          appliedBaselineKey: sharedBaselineKey(v1),
        },
        null,
      ),
    ).toMatchObject({ kind: "draft-conflict" });
  });

  it("does not reapply the same baseline after explicit draft acceptance", () => {
    expect(
      nextSharedBaselineTransition(
        {
          appId: "21",
          initializedAppId: "21",
          usernameDirty: true,
          baseline: v2,
          appliedBaselineKey: sharedBaselineKey(v2),
        },
        v2,
      ),
    ).toMatchObject({ kind: "unchanged" });
  });
});
