// Lines with a derivative or a small change, in every way we know of writing them. The tests of the proof checker
// and of the step checker both use this list. With every letter a number, they would all look like products.
export const derivatives = [
  '\\frac{d}{dx}x^{2}', '\\frac{d}{dx}\\left[x^{2}\\right]', '\\dfrac{d}{dx}x^{2}', '\\frac{ d }{ d x }x^{2}', '\\frac d{dx}x^{2}', '\\frac{dy}{dx}', '\\frac{d\\,y}{d\\,x}',
  '\\frac{d^{2}y}{dx^{2}}', '\\frac{d^2}{dx^2}x', '\\frac{\\mathrm{d}}{\\mathrm{d}x}x', '\\frac{\\differentialD y}{\\differentialD x}', '\\frac{d}{d\\theta}x', '\\frac{d}{d\\lambda}x',
  '\\frac{d\\lambda}{d\\mu}', '\\frac{d}{d(x^{2})}x', '\\frac{d\\left(x^{2}\\right)}{d\\left(x\\right)}', 'dy/dx', 'd/d\\lambda', 'd(x^{2}+1)/d\\lambda', 'x(d\\mu/d\\lambda+1)', '\\frac{dy}{y}', 'x\\,dx', 'x d x', '\\frac{1}{\\frac{d}{dx}x}', '\\frac{\\partial y}{\\partial x}',
  // Braces, spaces, fonts, subscripts and other kinds of fraction change nothing.
  '\\frac{d}{d{x}}x^{2}', '\\frac{{d}}{{d}x}x^{2}', '\\frac{d}{{dx}}x', '\\frac{d}{d{}x}x', '\\frac{d{y}}{d{x}}', '\\frac{d}{d~x}x', '\\frac{d}{d\\;x}x', '\\frac{d}{d\\quad x}x',
  '\\frac{d}{d{\\epsilon}}x', '\\frac{d}{d\\,\\nu}x', '\\frac{\\mathrm d}{\\mathrm d x}x', '\\frac{\\mathrm{d}y}{\\mathrm{dx}}', '\\frac{\\text{d}}{\\text{d}\\eta}x',
  '\\frac{d}{dx_{1}}x', '\\frac{d}{d\\epsilon_{1}}x', '\\frac{d}{d{x_{1}}}x', '\\dfrac{d}{d\\eta}x', '\\tfrac{d}{d\\nu}x', '\\cfrac{d}{d{\\nu}}x', '{d\\over d(x)}x',
  '\\frac{d}{d\\sqrt{x}}x', '\\frac{d^{n}}{d\\left(x\\right)^{n}}x', '\\frac{(d)}{d(x)}x', '\\frac{d}{(d(x))}x', '\\frac{d(x)+1}{d(y)}', '\\frac{d}{d\\pi}x', 'd\\div d(x)', 'x\\,d\\Omega', 'x\\,d\\varepsilon',
  '\\partial x', '\\dfrac{\\partial}{\\partial\\epsilon}x', '\\tfrac{\\partial}{\\partial x_{1}}x',
  // A plain d beside a real dx.
  '\\frac{d}{4}\\,dx', 'd+\\frac{dy}{dx}',
  // Without a fraction: spaced out, in braces, or around one term, a power or a root.
  '2x d x', '2x\\,d x', '2x\\, d\\, x', 'x^{2}{d}x', '2x{d}{x}', '2x\\mathrm{d} x', '2x\\,\\text{d} x', 't d t', '2x d(x)', '2x d\\left(x\\right)', '2x{d}(x)', '\\frac{3d}{dx}', '\\frac{2d}{d(x)}x^{2}',
  'd(x^{2})', 'd(x^{2}+1)', 'd(3x)', 'd(-x)', 'd[x^{2}]', 'd(\\sqrt{x}+1)', '(d(x))^{-1}d(x^{2})', '\\int 2x d x', '\\sqrt{x}{d}x', '\\frac{1}{2}{d}x', 'd\\{x^{2}\\}',
  // d(t)=60t+20 names a function. These don't: another d follows, or t isn't on the right.
  'd(x)=2t\\,d(t)', 'd(y)=2x d x', 'd(u)=2x',
];
