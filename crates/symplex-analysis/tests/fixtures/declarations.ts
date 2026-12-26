export interface Reader { read(): string }
export class Left {
    private read() { function nested() {} }
}
class Right { read() {} }
export const read = (id: number): number => id;
export default function outer() {
    const read = () => { function nested() {} };
    return read();
}
