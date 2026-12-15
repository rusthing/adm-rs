import { describe, expect, it } from "vitest";
import {
  sharedBaselineFromStatus,
  sharedCredentialWritePath,
} from "./appAccessWriteContract";

describe("shared credential write contract", () => {
  it("accepts 0/0 for first creation", () => {
    expect(
      sharedBaselineFromStatus({
        sharedCredentialId: "0",
        sharedCredentialVersion: "0",
      }),
    ).toEqual({ id: "0", version: "0" });
  });

  it.each([
    [{}],
    [{ sharedCredentialId: "1" }],
    [{ sharedCredentialVersion: "2" }],
    [{ sharedCredentialId: "", sharedCredentialVersion: "2" }],
    [{ sharedCredentialId: "1", sharedCredentialVersion: "" }],
    [null],
  ])("fails closed when old adm omits baseline: %j", (status) => {
    expect(sharedBaselineFromStatus(status)).toBeNull();
  });

  it("uses the v2 path absent from old adm", () => {
    expect(sharedCredentialWritePath("21")).toBe(
      "/adm/app/21/access/shared-v2",
    );
  });
});
