import { describe, expect, it } from "vitest";

import { DEVICE_ID_KEY, deviceLabel, getDeviceId, randomDeviceId } from "./device";

describe("device", () => {
  it("device_id acak 128-bit dalam heksadesimal", () => {
    const id = randomDeviceId();
    expect(id).toMatch(/^[0-9a-f]{32}$/);
    expect(randomDeviceId()).not.toBe(id);
  });

  it("disimpan di gocbt_device_id dan dipakai ulang", () => {
    const first = getDeviceId();
    expect(localStorage.getItem(DEVICE_ID_KEY)).toBe(first);
    expect(getDeviceId()).toBe(first);
  });

  it("nilai tersimpan yang tidak sah diganti", () => {
    localStorage.setItem(DEVICE_ID_KEY, "bukan-id");
    const id = getDeviceId();
    expect(id).toMatch(/^[0-9a-f]{32}$/);
    expect(localStorage.getItem(DEVICE_ID_KEY)).toBe(id);
  });

  it("device_label dari user agent", () => {
    expect(
      deviceLabel(
        "Mozilla/5.0 (Linux; Android 14; SM-A145F) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36",
      ),
    ).toBe("Chrome · Android");
    expect(
      deviceLabel(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0",
      ),
    ).toBe("Edge · Windows");
    expect(
      deviceLabel(
        "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
      ),
    ).toBe("Safari · iOS");
    expect(deviceLabel("")).toBe("");
  });
});
