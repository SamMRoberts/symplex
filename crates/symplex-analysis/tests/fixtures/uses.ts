import { fetch as load, send } from "./client";
export { load as read };
class Left { get() {} }
class Right { get() {} }
function run(id: Id) {
    left.get(id);
    right.get(id);
    load(id);
    load(id);
    { const load = other; load(id); }
    unknown();
}
