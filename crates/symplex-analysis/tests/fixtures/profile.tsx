import { useState as state, use } from "react";
import { User as Card } from "./user";
function Helper() { return 42; }
function useSession() { return session; }
export const Profile = (props: Props) => {
    if (props.ready) { state(0); } else { use(session); }
    useSession();
    return (<div><Card /><Unknown /></div>);
};
function Page() { return <Profile />; }
