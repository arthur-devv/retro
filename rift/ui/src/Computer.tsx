import { useEffect, useState } from "react";
import type { Hardware } from "./bindings";
import { bytes } from "./format";
import * as ipc from "./ipc";
import { Facts } from "./Split";

/** Null until Rust has looked. */
export function useHardware(): Hardware | null {
  const [found, setFound] = useState<Hardware | null>(null);
  useEffect(() => void ipc.hardware().then(setFound), []);
  return found;
}

/** What this computer is made of, as far as games care. */
export function ComputerFacts({ hardware: found }: { hardware: Hardware }) {
  return (
    <Facts
      facts={[
        ["Processor", [found.processor, `${found.threads} threads`, found.vectors].filter(Boolean).join("  ·  ")],
        ["Memory", bytes(found.memory)],
        ...found.graphics.map((g): [string, string] => [
          "Graphics",
          [g.name, g.driver, g.vulkan && `Vulkan ${g.vulkan}`].filter(Boolean).join("  ·  "),
        ]),
        ["System", `${found.system}  ·  ${found.kernel}`],
      ]}
    />
  );
}
