export const View = ({items}: Props, ...extra: number[]) => {
    if (items) {
        return <div><ul>{items.map(item => {
            if (item) return <li/>;
        })}</ul></div>;
    }
    return <div/>;
};
