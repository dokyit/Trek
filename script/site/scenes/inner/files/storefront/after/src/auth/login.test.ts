import { expect, test } from "vitest";
import { login } from "./login";

test("turns down a wrong password", async () => {
  await expect(login("ada@example.com", "wrong")).rejects.toThrow();
});
