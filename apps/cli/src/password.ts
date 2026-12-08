// Pregunta una contraseña enmascarada en la terminal.

import readline from "node:readline";

export async function askPassword(prompt: string): Promise<string> {
  const rl = readline.createInterface({
    input: process.stdin,
    output: process.stdout,
    terminal: true,
  });
  // readline ecoa cada tecla; se intercepta para mostrar '*' salvo el prompt.
  const output = process.stdout;
  const internal = rl as unknown as {
    _writeToOutput: (chunk: string) => void;
  };
  internal._writeToOutput = (chunk: string) => {
    if (chunk.includes(prompt) || chunk === "\n" || chunk === "\r\n") {
      output.write(chunk);
    } else {
      output.write("*");
    }
  };
  const answer = await new Promise<string>((resolve) =>
    rl.question(prompt, resolve),
  );
  rl.close();
  process.stdout.write("\n");
  return answer;
}

export async function askConfirm(question: string): Promise<boolean> {
  const rl = readline.createInterface({
    input: process.stdin,
    output: process.stdout,
  });
  const answer = await new Promise<string>((resolve) =>
    rl.question(`${question} [s/N] `, resolve),
  );
  rl.close();
  return ["s", "si", "sí", "y", "yes"].includes(answer.trim().toLowerCase());
}
