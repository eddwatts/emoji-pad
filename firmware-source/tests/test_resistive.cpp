#include "resistive_calibration.h"
#include <cassert>
#include <initializer_list>
#include <cstdio>
using namespace resistive_calibration;
static Raw orient(uint16_t x,uint16_t y,bool swap,bool invx,bool invy){
    if(invx)x=4095-x;
    if(invy)y=4095-y;
    return swap?Raw{y,x}:Raw{x,y};
}
int main(){
    for(bool swap:{false,true})for(bool invx:{false,true})for(bool invy:{false,true}){
        Raw p[4]={orient(400,500,swap,invx,invy),orient(3600,500,swap,invx,invy),
                  orient(3600,3500,swap,invx,invy),orient(400,3500,swap,invx,invy)};
        Fit f;
        assert(fit(p,f));
        assert(f.swap==swap);
        for(int i=0;i<4;++i){Raw q=map(f,p[i]);assert(q.x==tx[i]&&q.y==ty[i]);}
        Raw centre=map(f,orient(2000,2000,swap,invx,invy));
        assert(centre.x==239&&centre.y==135);
        Raw topLeft=map(f,orient(0,0,swap,invx,invy));
        Raw bottomRight=map(f,orient(4095,4095,swap,invx,invy));
        assert(topLeft.x==0&&topLeft.y==0);
        assert(bottomRight.x==479&&bottomRight.y==271);
    }
    Fit f;
    Raw shortSpan[4]={{100,100},{200,100},{200,200},{100,200}};
    assert(!fit(shortSpan,f));
    Raw wrongOrder[4]={{300,300},{3800,3800},{3800,300},{300,3800}};
    assert(!fit(wrongOrder,f));
    Raw outlier[4]={{400,500},{3600,500},{2800,3500},{400,3500}};
    assert(!fit(outlier,f));
    Raw range[4]={{400,500},{3600,500},{6000,3500},{400,3500}};
    assert(!fit(range,f));
    uint16_t a[5]={4000,100,101,99,0};assert(median5(a)==100);
    puts("Resistive calibration: 8 orientations, corners, centre, edge clamping, invalid calibration, median passed.");
}
