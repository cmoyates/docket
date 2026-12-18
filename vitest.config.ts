import { defineConfig } from "vitest/config";

// Test taxonomy is encoded in file names so each tier can run on its own:
//   *.test.ts              unit          (fast; `just test-fast`)
//   *.property.test.ts     property      (fast-check / it.prop)
//   *.integration.test.ts  integration   (crosses package or process boundaries)
const workspaceRoots = ["apps/*", "packages/*"];
const testFiles = (suffix: string): string[] =>
  workspaceRoots.map((root) => `${root}/{src,test}/**/*${suffix}`);
const nonUnitTestFiles = [...testFiles(".property.test.ts"), ...testFiles(".integration.test.ts")];

export default defineConfig({
  test: {
    passWithNoTests: false,
    restoreMocks: true,
    sequence: { shuffle: false },
    projects: [
      {
        extends: true,
        test: { name: "unit", include: testFiles(".test.ts"), exclude: nonUnitTestFiles },
      },
      { extends: true, test: { name: "property", include: testFiles(".property.test.ts") } },
      {
        extends: true,
        test: { name: "integration", include: testFiles(".integration.test.ts") },
      },
    ],
    coverage: {
      provider: "v8",
      include: workspaceRoots.map((root) => `${root}/src/**/*.ts`),
      exclude: ["**/*.test.ts"],
      reporter: ["text-summary", "html", "lcov"],
      reportsDirectory: "coverage/ts",
    },
  },
});
