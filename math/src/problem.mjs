/** Why Nibla can't answer. `code` is for the app to turn into words, `at` is where in the LaTeX. */
export class Problem extends Error {
  constructor(code, detail, at) {
    super(detail);
    this.code = code;
    this.at = at;
  }
}
