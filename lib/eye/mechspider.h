static void mechspider(bool first) {
    lg_clock(first);
    for (int j = 0; j < GH; j++)
        for (int i = 0; i < GW; i++)
            cell(i, j, ' ', .02f, .02f, .03f);
}
