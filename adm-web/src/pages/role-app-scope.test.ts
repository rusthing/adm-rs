import { describe, expect, it } from "vitest";
import {
  appIdsWithMenus,
  inheritedVisibleAppIds,
  isLegacyMenuAppScope,
  type RoleAppMenuItem,
} from "./role-app-scope";

const menus: RoleAppMenuItem[] = [
  { id: "m1", appId: "adm", enabled: true, visible: true },
  { id: "m2", appId: "msg", enabled: true, visible: true },
  { id: "m3", appId: "msg", enabled: false, visible: true },
  { id: "m4", appId: "alarm", enabled: true, visible: false },
];

describe("role app scope", () => {
  it("classifies apps by all menu records, including disabled or hidden menus", () => {
    expect([...appIdsWithMenus(menus)].sort()).toEqual(["adm", "alarm", "msg"]);
  });

  it("derives visible apps only from selected enabled and visible menus", () => {
    expect([...inheritedVisibleAppIds(menus, new Set(["m1", "m2", "m3", "m4"]))].sort()).toEqual([
      "adm",
      "msg",
    ]);
    expect(inheritedVisibleAppIds(menus, new Set())).toEqual(new Set());
  });

  it("treats menu-app bindings as legacy and menu-less app bindings as manual", () => {
    const withMenus = appIdsWithMenus(menus);
    expect(isLegacyMenuAppScope("adm", withMenus)).toBe(true);
    expect(isLegacyMenuAppScope("life", withMenus)).toBe(false);
  });
});
