"""Validate Study Planner designs through the native desktop engine HTTP API."""
import json
import os
from pathlib import Path
import subprocess
from urllib.error import HTTPError
from urllib.request import Request, urlopen

import numpy as np
from scipy.integrate import quad
from scipy.optimize import brentq
from scipy.stats import beta, gamma, expon, hypergeom, chi, poisson, fisher_exact, logistic, uniform, binom, ncx2, chi2, f, ncf, nct, norm, t

binary = Path(__file__).resolve().parents[1] / "target/debug" / ("statsem-engine.exe" if os.name == "nt" else "statsem-engine")
designs = {
    "hotelling_one": (3, 117, 30),
    "hotelling_two": (3, 116, 0.25 * 40 * 80 / 120),
    "factorial_anova": (1, 117, 30),
    "factorial_ancova": (1, 112, 30),
    "rm_between": (2, 117, 30 * 4 / 2.5),
    "rm_within": (2.25, 263.25, 180),
    "rm_interaction": (4.5, 263.25, 180),
}

with subprocess.Popen([str(binary), "--host", "127.0.0.1", "--port", "0"], stdout=subprocess.PIPE, text=True) as process:
    try:
        url = process.stdout.readline().split()[1] + "/power/plan"
        def run(payload):
            request = Request(url, data=json.dumps(payload).encode(), headers={"Content-Type": "application/json"})
            with urlopen(request, timeout=60) as response:
                return json.load(response)
        observed = Path(__file__).with_name("fixtures") / "gpower-3.1.9.6-a-priori.json"
        for case in json.loads(observed.read_text())["cases"]:
            expected = case["gpower"]
            result = run(case["input"])
            assert result["sample_size"] == expected["sample_size"], case
            assert result["df2"] == expected["df2"], case
            np.testing.assert_allclose(
                [result["critical_t"], result["achieved_power"], result["noncentrality"]],
                [expected["critical_t"], expected["achieved_power"], expected["noncentrality_shift"]],
                rtol=0, atol=1e-7, err_msg=str(case["input"]),
            )
        curve=run(dict(test="power_curve",design=dict(test="independent_t",tails="two",effect_size=.5,alpha=.05),
                       sample_sizes=[90,48,72],allocation_ratio=2))["curve"]
        assert [p["sample_size"] for p in curve]==[48,72,90]
        for point in curve:
            a,b,n=(point[k] for k in ("group_1","group_2","sample_size"))
            assert b==2*a
            delta=.5*np.sqrt(a*b/n)
            crit=t.isf(.025,n-2)
            np.testing.assert_allclose(point["power"],nct.sf(crit,n-2,delta)+nct.cdf(-crit,n-2,delta),atol=1e-8)
        comparison=run(dict(test="power_curve",design=dict(test="independent_t",tails="two",effect_size=.5,alpha=.05),
                            sample_sizes=[48,72,90],allocation_ratio=2,parameter="effect_size",values=[.3,.7]))
        assert [series["value"] for series in comparison["series"]]==[.3,.7]
        for series in comparison["series"]:
            for point in series["points"]:
                a,b,n=(point[k] for k in ("group_1","group_2","sample_size"))
                delta=series["value"]*np.sqrt(a*b/n)
                crit=t.isf(.025,n-2)
                np.testing.assert_allclose(point["power"],nct.sf(crit,n-2,delta)+nct.cdf(-crit,n-2,delta),atol=1e-8)
        for family, fields, law, x in [
            ("normal",dict(mean=-2,sd=3),norm(-2,3),1.2),
            ("t",dict(df1=7,noncentrality=-2),nct(7,-2),-1.5),
            ("f",dict(df1=3,df2=27,noncentrality=2),ncf(3,27,2),1.5),
            ("chi_square",dict(df1=5,noncentrality=3),ncx2(5,3),9),
            ("binomial",dict(trials=17,event_probability=.4),binom(17,.4),5.5),
            ("poisson",dict(mean=8),poisson(8),6.25),
            ("beta",dict(shape_a=2,shape_b=3),beta(2,3),.4),
            ("gamma",dict(shape_a=3,rate=2),gamma(3,scale=.5),1.2),
            ("exponential",dict(rate=4),expon(scale=.25),.3),
            ("uniform",dict(minimum=-2,maximum=4),uniform(-2,6),.3),
            ("hypergeometric",dict(population=30,successes=12,trials=10),hypergeom(30,12,10),3.25),
            ("multiple_r2",dict(sample_size=30,predictors=3,population_r2=0),beta(1.5,13),.25),
        ]:
            args=dict(test="distribution",family=family,**fields)
            result=run(dict(args,value=x,operation="probability"))
            ref_x=int(np.floor(x)) if family in ("binomial","poisson","hypergeometric") else x
            np.testing.assert_allclose([result["cdf"],result["upper_tail"]],[law.cdf(ref_x),law.sf(ref_x)],atol=1e-8,err_msg=family)
            for probability in (.07,.95):
                result=run(dict(args,value=probability,operation="quantile"))
                np.testing.assert_allclose(result["quantile"],law.ppf(probability),atol=2e-7)
        for design, (df1, df2, nc) in designs.items():
            base = dict(test=design, outcomes=3, groups=3, covariates=5, degrees_of_freedom=1,
                        allocation_ratio=2, group_1=40, group_2=80, sample_size=120,
                        effect_size=0.2, alpha=0.05, measurements=4, epsilon=0.75, correlation=0.5)
            expected = ncf.sf(f.isf(0.05, df1, df2), df1, df2, nc * (0.2 / 0.5)**2)
            for mode in ("post_hoc", "criterion", "sensitivity", "compromise", "a_priori"):
                result = run(dict(base, analysis_type=mode, power=expected, beta_alpha_ratio=(1-expected)/0.05))
                if mode == "a_priori":
                    # Integer search at a floating-point boundary may take one extra allocation.
                    step = 1 if design == "hotelling_one" else 3
                    assert 120 <= result["sample_size"] <= 120 + step, result
                else:
                    np.testing.assert_allclose([result["df1"], result["df2"], result["effect_size"], result["alpha"], result["achieved_power"]],
                                               [df1, df2, 0.2, 0.05, expected], rtol=2e-7)
            print(design, "passed all five modes", flush=True)
        for test,c,p in [("manova_special",1,2),("manova_between",2,2),("manova_within",1,4),("manova_interaction",2,4)]:
            r=run(dict(test=test,analysis_type="a_priori",groups=3,measurements=3,outcomes=2,
                       degrees_of_freedom=1,wilks_lambda=.8,alpha=.05,power=.8))
            n=r["sample_size"]
            scale=np.sqrt(((p*c)**2-4)/(p*p+c*c-5)) if min(p,c)>1 else 1
            def reference(total):
                df1=p*c
                df2=scale*(total-3-(p-c+1)/2)-(df1-2)/2
                return ncf.sf(f.isf(.05,df1,df2),df1,df2,total*scale*(.8**(-1/scale)-1))
            np.testing.assert_allclose(r["achieved_power"],reference(n),atol=1e-8)
            assert reference(n-3)<.8<=reference(n)
        # Check fixed-N MANOVA mode inversions against SciPy.
        for design, extra, df1, df2 in [
            ("manova_special", dict(degrees_of_freedom=1), 2, 76),
            ("manova_between", dict(measurements=3), 4, 152),
            ("manova_within", dict(measurements=3), 4, 74),
            ("manova_interaction", dict(measurements=3), 8, 148),
            ("mancova", dict(covariates=2), 4, 148),
        ]:
            scale = 1 if design in ("manova_special", "manova_within") else 2
            nc = 80 * scale * (.8**(-1/scale)-1)
            target = ncf.sf(f.isf(.05,df1,df2),df1,df2,nc)
            for mode in ("post_hoc","criterion","compromise","sensitivity"):
                r=run(dict(test=design,analysis_type=mode,groups=2 if scale==1 else 3,
                           sample_size=80 if scale==1 else 81,outcomes=2,wilks_lambda=.8,alpha=.05,
                           power=target,beta_alpha_ratio=(1-target)/.05,**extra))
                n=r["sample_size"]
                rank=(2 if scale==1 else 3)+extra.get("covariates",0)
                a=4 if design in ("manova_within","manova_interaction") else 2
                c=df1/a
                df=scale*(n-rank-(a-c+1)/2)-(df1-2)/2
                expected=ncf.sf(f.isf(r["alpha"],df1,df),df1,df,n*scale*(r["wilks_lambda"]**(-1/scale)-1))
                np.testing.assert_allclose(r["achieved_power"],expected,atol=1e-8)
                if mode in ("criterion","sensitivity"):
                    np.testing.assert_allclose(r["achieved_power"],target,atol=1e-8)
                if mode=="compromise":
                    np.testing.assert_allclose(r["beta"]/r["alpha"],(1-target)/.05,atol=1e-8)
        published=run(dict(test="manova_within",analysis_type="post_hoc",groups=3,
                           measurements=3,outcomes=1,sample_size=90,alpha=.05,
                           manova_statistic="pillai",population_trace=.1791))
        np.testing.assert_allclose(published["achieved_power"],.980,atol=.00055)
        for statistic, df2, effect, population in [
            ("wilks",152,(.8**(-.5)-1),.8),
            ("pillai",156,.2/1.8,.2),
            ("hlt1",152,.2/2,.2),
            ("hlt2",4+6*(78**2-78*7+10)/(78*5-9),.2/2,.2),
        ]:
            for algorithm in ("os","mp"):
                multiplier=162 if algorithm=="os" else df2
                if statistic=="hlt2" and algorithm=="mp":
                    multiplier=2*df2*(78-2-1)/(df2-2)
                args=dict(test="manova",analysis_type="post_hoc",groups=3,outcomes=2,
                          sample_size=81,alpha=.05,manova_statistic=statistic,manova_algorithm=algorithm,
                          population_trace=population,wilks_lambda=population)
                # The residual df here is 78 and Wilks has scale 2.
                if statistic=="wilks":
                    df2=154
                    if algorithm=="mp": multiplier=df2
                power=ncf.sf(f.isf(.05,4,df2),4,df2,multiplier*effect)
                result=run(args)
                np.testing.assert_allclose([result["df2"],result["achieved_power"]],[df2,power],atol=1e-9)
                recovered=run(dict(args,analysis_type="sensitivity",power=power))
                np.testing.assert_allclose(recovered.get("wilks_lambda",recovered.get("population_trace")),population,atol=1e-9)
        # Independently sum tables across a dense feasible null grid, including
        # the endpoints. The fixtures have well-separated adjacent cutoffs.
        for a,b,p,q,offset,tails in [(6,8,.12,.78,0.,"two"),(7,9,.18,.82,.15,"one"),(8,7,.8,.15,-.18,"two")]:
            x,y=np.meshgrid(np.arange(a+1),np.arange(b+1),indexing="ij")
            difference=y/b-x/a-offset
            score=np.abs(difference) if tails=="two" else np.sign(q-p-offset)*difference
            grid=np.linspace(max(0,-offset),min(1,1-offset),4001)
            null=(binom.pmf(x.ravel(),a,grid[:,None])*binom.pmf(y.ravel(),b,np.clip(grid+offset,0,1)[:,None]))
            for cutoff in np.unique(score[score>0]):
                selected=score>=cutoff-1e-12
                size=null[:,selected.ravel()].sum(axis=1).max()
                if size<=.05:
                    break
            power=(binom.pmf(x,a,p)*binom.pmf(y,b,q))[selected].sum()
            r=run(dict(test="proportions_unconditional",sample_size=a+b,group_1=a,group_2=b,proportion_1=p,
                       proportion_2=q,null_difference=offset,tails=tails,alpha=.05,analysis_type="post_hoc"))
            np.testing.assert_allclose(r["achieved_power"],power,atol=1e-12)
            assert size-1e-12<=r["size_upper_bound"]<=.05
        a,b,p,q=8,11,.18,.7
        x,y=np.meshgrid(np.arange(a+1),np.arange(b+1),indexing="ij")
        r,s=y/b,x/a
        combined=(x+y)/(a+b)
        difference=np.abs(r-s)
        grid=np.linspace(0,1,4001)
        null=binom.pmf(x.ravel(),a,grid[:,None])*binom.pmf(y.ravel(),b,grid[:,None])
        for ordering in ("pooled","pooled_cc","unpooled","unpooled_cc","likelihood","t"):
            if ordering=="likelihood":
                def xlogx(value):
                    return value*np.log(np.maximum(1,value))
                score=2*(xlogx(x)+xlogx(y)+xlogx(a-x)+xlogx(b-y)+xlogx(a+b)-xlogx(a)-xlogx(b)-xlogx(x+y)-xlogx(a+b-x-y))
                score[difference==0]=0
            else:
                inv=1/a+1/b
                if ordering.startswith("unpooled"): var=s*(1-s)/a+r*(1-r)/b
                elif ordering=="t": var=(a*s*(1-s)+b*r*(1-r))*inv/(a+b-2)
                else: var=combined*(1-combined)*inv
                delta=np.maximum(0,difference-(.5*inv if ordering.endswith("_cc") else 0))
                with np.errstate(divide='ignore',invalid='ignore'):
                    score=np.where(delta==0,0,delta/np.sqrt(var))
            for cutoff in np.unique(score[score>1e-12]):
                selected=score>=cutoff-1e-11
                size=null[:,selected.ravel()].sum(axis=1).max()
                if size<=.05:
                    break
            power=(binom.pmf(x,a,p)*binom.pmf(y,b,q))[selected].sum()
            result=run(dict(test="proportions_unconditional",analysis_type="post_hoc",sample_size=a+b,group_1=a,group_2=b,
                            proportion_1=p,proportion_2=q,null_difference=0,exact_ordering=ordering,tails="two",alpha=.05))
            np.testing.assert_allclose(result["achieved_power"],power,atol=1e-12,err_msg=ordering)
            assert size-1e-12<=result["size_upper_bound"]<=.05
        for measure,ratio in [("risk_ratio",1.5),("odds_ratio",.6),("odds_ratio",2.0)]:
            a,b,p,q=7,9,.15,.78
            transform=(lambda x:ratio*x) if measure=="risk_ratio" else (lambda x:ratio*x/(1-x+ratio*x))
            x,y=np.meshgrid(np.arange(a+1),np.arange(b+1),indexing="ij")
            score=np.abs(y/b-transform(x/a))
            grid=np.linspace(0,min(1,1/ratio) if measure=="risk_ratio" else 1,4001)
            null=(binom.pmf(x.ravel(),a,grid[:,None])*binom.pmf(y.ravel(),b,np.clip(transform(grid),0,1)[:,None]))
            for cutoff in np.unique(score[score>1e-12]):
                selected=score>=cutoff-1e-12
                size=null[:,selected.ravel()].sum(axis=1).max()
                if size<=.05:
                    break
            power=(binom.pmf(x,a,p)*binom.pmf(y,b,q))[selected].sum()
            result=run(dict(test="proportions_unconditional",sample_size=a+b,group_1=a,group_2=b,
                            proportion_1=p,proportion_2=q,null_measure=measure,null_ratio=ratio,
                            tails="two",alpha=.05,analysis_type="post_hoc"))
            np.testing.assert_allclose(result["achieved_power"],power,atol=1e-12)
            assert size-1e-12<=result["size_upper_bound"]<=.05
        approximate=dict(test="proportions_unconditional",null_difference=0,exact_through=120,
                         proportion_1=.45,proportion_2=.55,tails="two",alpha=.05,allocation_ratio=1)
        planned=run(dict(approximate,analysis_type="a_priori",power=.8))
        a,b=planned["group_1"],planned["group_2"]
        assert a+b>120 and planned["size_upper_bound"] is None
        pooled=(a*.45+b*.55)/(a+b)
        crit=norm.isf(.025)*np.sqrt(pooled*(1-pooled)*(1/a+1/b))
        spread=np.sqrt(.45*.55*(1/a+1/b))
        power=norm.sf(crit,.1,spread)+norm.cdf(-crit,.1,spread)
        np.testing.assert_allclose(planned["achieved_power"],power,atol=1e-9)
        assert power>=.8
        exact=dict(test="proportions_unconditional",proportion_1=.08,proportion_2=.81,
                   null_difference=.1,tails="one",alpha=.05,allocation_ratio=1)
        planned=run(dict(exact,analysis_type="a_priori",power=.7))
        for n in range(2,planned["sample_size"]+1):
            a=(n+1)//2
            fixed=run(dict(exact,analysis_type="post_hoc",sample_size=n,group_1=a,group_2=n-a))
            assert (fixed["achieved_power"]>=.7)==(n==planned["sample_size"])
        # Published examples from chapters 15, 16, 26 and 27 of the 2023 manual.
        for design, extra, expected_n in [
            ("variance_ratio", dict(effect_size=1.5,allocation_ratio=1,tails="two"), 386),
            ("variance_one", dict(effect_size=2/3,tails="one"), 81),
            ("point_biserial", dict(effect_size=.25,tails="one",power=.95),164),
        ]:
            r = run(dict({"test":design,"analysis_type":"a_priori","alpha":.05,"power":.8}, **extra))
            assert r["sample_size"] == expected_n, r
        q = np.arctanh(.75) - np.arctanh(.88)
        for n2 in [206,260]:
            shift = abs(q) / np.sqrt(1/48+1/(n2-3))
            expected = norm.cdf(shift-norm.isf(.025)) + norm.cdf(-shift-norm.isf(.025))
            r = run(dict(test="correlation_two",analysis_type="post_hoc",sample_size=51+n2,group_1=51,group_2=n2,effect_size=q,alpha=.05,tails="two"))
            np.testing.assert_allclose(r["achieved_power"],expected,rtol=1e-8)
        for design, effect in [("variance_one",1.5),("variance_ratio",1.5),("point_biserial",.25),("correlation_two",.4)]:
            if design.startswith("variance"):
                dist = chi2(119) if design=="variance_one" else f(39,79)
                power = dist.cdf(dist.ppf(.025)/effect)+dist.sf(dist.isf(.025)/effect)
            elif design=="point_biserial":
                cutoff=t.isf(.025,118)
                dist=nct(118,effect*np.sqrt(120/(1-effect**2)))
                power=dist.cdf(-cutoff)+dist.sf(cutoff)
            else:
                shift=effect/np.sqrt(1/37+1/77)
                power=norm.cdf(shift-norm.isf(.025))+norm.cdf(-shift-norm.isf(.025))
            for mode in ("post_hoc","sensitivity","criterion","compromise"):
                r=run(dict(test=design,analysis_type=mode,sample_size=120,group_1=40,group_2=80,
                           effect_size=effect,alpha=.05,tails="two",power=power,beta_alpha_ratio=(1-power)/.05))
                np.testing.assert_allclose([r["effect_size"],r["alpha"],r["achieved_power"]],[effect,.05,power],rtol=1e-7)
        base = dict(test="exact_proportion",analysis_type="post_hoc",alpha=.05,
                    null_probability=.65,effect_size=.15,sample_size=20,tails="one")
        r=run(base)
        assert r["upper_critical"]==17 and r["lower_critical"] is None
        np.testing.assert_allclose([r["actual_alpha"],r["achieved_power"]],[.044376,.411449],atol=6e-7)
        for mode in ("post_hoc","a_priori","sensitivity"):
            settings=dict(base,analysis_type=mode,power=.3)
            plain=run(settings)
            generic=run(dict(settings,test="binomial_generic",effect_size=.8))
            np.testing.assert_allclose([generic["sample_size"],generic["achieved_power"],generic["effect_size"]],
                                       [plain["sample_size"],plain["achieved_power"],plain["alternative_probability"]])
        for test,p0 in [("exact_sign",.5),("exact_proportion",.65)]:
            for g in [-.15,.15]:
                for method in ["equal","minor","closest"]:
                    r=run(dict(base,test=test,effect_size=g,tails="two",balancing=method))
                    lo=r["lower_critical"] if r["lower_critical"] is not None else -1
                    hi=r["upper_critical"] if r["upper_critical"] is not None else 21
                    reject=(np.arange(21)<=lo)|(np.arange(21)>=hi)
                    ref=[binom.pmf(np.arange(21),20,p)[reject].sum() for p in (p0,p0+g)]
                    np.testing.assert_allclose([r["actual_alpha"],r["achieved_power"]],ref,rtol=1e-10)
                    assert r["actual_alpha"]<=.05
                    recovered=run(dict(base,test=test,analysis_type="sensitivity",direction="increase" if g>0 else "decrease",
                                       tails="two",balancing=method,power=ref[1]))
                    np.testing.assert_allclose(recovered["effect_size"],g,rtol=1e-10)
        assert run(dict(base,analysis_type="a_priori",power=.3))["sample_size"]==16
        for design,n,group1,parent,d,correct,tails,expected in [
            ("wilcoxon_one",649,0,"normal",.1,False,"one",.8000589),
            ("wilcoxon_one",11,0,"laplace",.8,False,"one",.8308341),
            ("wilcoxon_paired",10,0,"laplace",1.13842,True,"two",.8534958),
            ("mann_whitney",201,67,"laplace",.375,True,"two",.8472103),
        ]:
            base=dict(test=design,sample_size=n,group_1=group1,group_2=n-group1,parent=parent,effect_size=d,
                      alpha=.05,continuity=correct,tails=tails)
            fixed=run(dict(base,analysis_type="post_hoc"))
            np.testing.assert_allclose(fixed["achieved_power"],expected,atol=2e-7,rtol=0)
            target=fixed["achieved_power"]
            for mode in ("sensitivity","criterion","compromise","a_priori"):
                r=run(dict(base,analysis_type=mode,power=target,allocation_ratio=2,beta_alpha_ratio=(1-target)/.05))
                if mode=="a_priori":
                    assert r["sample_size"]==n, r
                else:
                    np.testing.assert_allclose([r["effect_size"],r["alpha"]],[d,.05],rtol=1e-8)
        # Independent integration on the probability scale for both other parent laws.
        for parent,law in [("logistic",logistic(scale=np.sqrt(3)/np.pi)),
                           ("uniform",uniform(loc=-np.sqrt(3),scale=2*np.sqrt(3)))]:
            for design in ["wilcoxon_paired","mann_whitney"]:
                shift=.35 if design=="mann_whitney" else .7
                conditional=lambda u: law.cdf(law.ppf(u)+shift)
                q=quad(conditional,0,1)[0]
                r=quad(lambda u: conditional(u)**2,0,1)[0]
                data=run(dict(test=design,analysis_type="post_hoc",tails="two",alpha=.05,effect_size=.35,parent=parent,
                              sample_size=48,group_1=16,group_2=32))
                moments=data["moments"]
                expected=[q,r,r] if design=="mann_whitney" else [law.cdf(.35),q,r]
                np.testing.assert_allclose([moments["p1"],moments["p2"],moments["p3"]],expected,rtol=1e-7)
        k=3/np.pi
        df=90*k-2
        d=.62
        delta=d*np.sqrt(k*30*60/90)
        cut=t.isf(.025,df)
        target=nct.sf(cut,df,delta)+nct.cdf(-cut,df,delta)
        for mode in ("post_hoc","criterion","compromise","sensitivity"):
            r=run(dict(test="mann_whitney",rank_method="are",parent="normal",analysis_type=mode,
                       group_1=30,group_2=60,sample_size=90,alpha=.05,tails="two",effect_size=d,
                       power=target,beta_alpha_ratio=(1-target)/.05))
            np.testing.assert_allclose([r["achieved_power"],r["effect_size"],r["alpha"],r["critical_t"]],
                                       [target,d,.05,cut],atol=1e-8)
        signed=dict(test="wilcoxon_paired",rank_method="are",parent="laplace",analysis_type="post_hoc",
                    sample_size=24,effect_size=.45,tails="two",alpha=.05)
        df=24*1.5-1
        shift=.45*np.sqrt(24*1.5)
        cut=t.isf(.025,df)
        result=run(signed)
        np.testing.assert_allclose(result["achieved_power"],nct.sf(cut,df,shift)+nct.cdf(-cut,df,shift),atol=1e-9)
        for design in ("mann_whitney","wilcoxon_paired"):
            normal=norm(loc=.4)
            if design=="mann_whitney":
                win=norm.cdf(.4/np.sqrt(2))
                moment=quad(lambda x: normal.pdf(x)*norm.cdf(x)**2,-10,10)[0]
                supplied=[win,moment,moment]
                extra=dict(group_1=30,group_2=40)
            else:
                win=norm.cdf(.4)
                sum_win=norm.cdf(.8/np.sqrt(2))
                moment=quad(lambda x: normal.pdf(x)*norm.cdf(x+.4)**2,-10,10)[0]
                supplied=[win,sum_win,moment]
                extra=dict(moment_joint=quad(lambda x:normal.pdf(x)*norm.cdf(x+.4),0,10)[0])
            args=dict(test=design,analysis_type="post_hoc",sample_size=70,effect_size=.4,alpha=.05,tails="two",**extra)
            manual=run(dict(args,rank_method="manual",**dict(zip(("moment_p1","moment_p2","moment_p3"),supplied))))
            integrated=run(args)
            np.testing.assert_allclose(manual["achieved_power"],integrated["achieved_power"],atol=1e-8)
        # Unequal-scale Mann–Whitney: integrate conditional probabilities in
        # both directions separately, with a common-distribution null cutoff.
        law=logistic(scale=np.sqrt(3)/np.pi)
        a,b,d,scale=31,47,.4,1.7
        def moment(fn,j):
            return quad(lambda u: fn(law.ppf(u))**j,0,1,epsabs=1e-11)[0]
        forward=lambda x:law.cdf(d+scale*x)
        reverse=lambda x:law.cdf((d+x)/scale)
        p=moment(forward,1)
        u,v=moment(forward,2),moment(reverse,2)
        variance=a*b*(p*(1-p)+(a-1)*(u-p*p)+(b-1)*(v-p*p))
        cutoff=norm.isf(.025)*np.sqrt(a*b*(a+b+1)/12)+.5
        shift=a*b*(p-.5)
        expected=norm.cdf((shift-cutoff)/np.sqrt(variance))+norm.cdf((-shift-cutoff)/np.sqrt(variance))
        r=run(dict(test="mann_whitney",analysis_type="post_hoc",sample_size=a+b,
                   group_1=a,group_2=b,effect_size=d,relative_sd=scale,parent="logistic",
                   tails="two",alpha=.05,continuity=True))
        np.testing.assert_allclose([r["achieved_power"],*r["moments"].values()],[expected,p,u,v],atol=1e-8)
        base=dict(test="mcnemar",analysis_type="post_hoc",alpha=.05,effect_size=.25,discordance=.4,
                  balancing="minor",tails="one",sample_size=50)
        def mcnemar_reference(n,two):
            power=size=0.
            for k in range(1,n+1):
                counts=np.arange(k+1)
                lower=binom.cdf(counts,k,.5)
                upper=binom.sf(counts-1,k,.5)
                minor=(upper<=.025) if two else np.zeros(k+1,dtype=bool)
                remaining=.05-binom.pmf(counts[minor],k,.5).sum()
                reject=(lower<=remaining)|minor
                weight=binom.pmf(k,n,.4)
                power+=weight*binom.pmf(counts[reject],k,.2).sum()
                size+=weight*binom.pmf(counts[reject],k,.5).sum()
            return power,size
        result=run(base)
        np.testing.assert_allclose([result["achieved_power"],result["actual_alpha"],result["p12"],result["p21"]],
                                   [*mcnemar_reference(50,False),.08,.32],atol=1e-12,rtol=0)
        assert abs(result["achieved_power"]-.839343)<2e-5
        for n,expected in [(50,.798241),(75,.930639),(100,.980441),(125,.994839),(150,.998658)]:
            fixed=run(dict(base,tails="two",sample_size=n))
            np.testing.assert_allclose([fixed["achieved_power"],fixed["actual_alpha"]],mcnemar_reference(n,True),atol=1e-12,rtol=0)
            assert abs(fixed["achieved_power"]-expected)<1e-4
        for fast in (True,False):
            settings=dict(base,fixed_discordance=fast)
            n=run(dict(settings,analysis_type="a_priori",power=.8))["sample_size"]
            assert run(dict(settings,sample_size=n))["achieved_power"]>=.8
            assert run(dict(settings,sample_size=n-1))["achieved_power"]<.8
        # Manual chapter 31: estimate the correlation and CI from 930 observed pairs.
        counts=np.array([203,186,167,374])
        cells=(counts+.5)/(counts.sum()+2)
        p,q=cells[2]+cells[3],cells[1]+cells[3]
        a,b=norm.ppf(p),norm.ppf(q)
        def joint_at(r):
            return quad(lambda x:norm.pdf(x)*norm.cdf((b-r*x)/np.sqrt(1-r*r)),-12,a)[0]
        expected_r=brentq(lambda r:joint_at(r)-cells[3],-.95,.95)
        drawer=dict(test="tetrachoric_effect_size",table_input="counts",cells=counts.tolist(),confidence=.95,position=0)
        exact=run(drawer)
        assert exact["sample_size"]==930 and exact["effect_size"]==exact["lower"]
        np.testing.assert_allclose([exact["correlation"],exact["proportion_1"],exact["proportion_2"]],[expected_r,p,q],atol=1e-10)
        np.testing.assert_allclose([exact["standard_error"],exact["lower"],exact["upper"]],[.0482,.240,.429],atol=.0005)
        np.testing.assert_allclose([exact["lower"],exact["upper"]],expected_r+np.array([-1,1])*norm.isf(.025)*exact["standard_error"])
        approximate=run(dict(drawer,tetrachoric_method="bonett_price",position=1))
        log_odds=np.log(cells[0]*cells[3]/(cells[1]*cells[2]))
        exponent=(1-abs(p-q)/5-(.5-min(p,q,1-p,1-q))**2)/2
        scale=norm.isf(.025)*np.sqrt(np.sum(1/(counts+.5)))
        expected_bp=np.cos(np.pi/(1+np.exp(exponent*(log_odds+np.array([-scale,0,scale])))))
        np.testing.assert_allclose([approximate["lower"],approximate["approximate_correlation"],approximate["effect_size"]],expected_bp,atol=1e-10)
        probabilities=run(dict(test="tetrachoric_effect_size",table_input="probabilities",cells=cells.tolist()))
        assert "sample_size" not in probabilities
        np.testing.assert_allclose(probabilities["effect_size"],expected_r,atol=1e-10)
        try:
            run(dict(test="tetrachoric_effect_size",table_input="probabilities",cells=[.5,.5,.5,.5]))
        except HTTPError as error:
            assert error.code==400
        else:
            raise AssertionError("A probability table with total 2 was accepted")
        base=dict(test="tetrachoric",effect_size=.2399846,null_correlation=0,proportion_1=.6019313,
                  proportion_2=.5815451,alpha=.05,tails="one",power=.95,sample_size=463)
        for mode in ("a_priori","post_hoc","criterion","compromise","sensitivity"):
            r=run(dict(base,analysis_type=mode,power=.95 if mode=="a_priori" else .950370,beta_alpha_ratio=(1-.950370)/.05))
            assert r["sample_size"]==463
            np.testing.assert_allclose([r["standard_error"],r["upper_critical"],r["achieved_power"]],
                                       [.074465,.122484,.950370],atol=2e-6,rtol=0)
        args=dict(test="tetrachoric",analysis_type="post_hoc",tetrachoric_method="bonett_price",sample_size=180,
                  proportion_1=.4,proportion_2=.65,null_correlation=.1,effect_size=.36,alpha=.05,tails="two")
        def bp(r):
            p,q=.4,.65
            a,b=norm.ppf(p),norm.ppf(q)
            joint=quad(lambda x:norm.pdf(x)*norm.cdf((b-r*x)/np.sqrt(1-r*r)),-12,a)[0]
            cells=np.array([joint,p-joint,q-joint,1-p-q+joint])
            c=(1-abs(p-q)/5-(.5-min(p,q,1-p,1-q))**2)/2
            w=(cells[0]*cells[3]/(cells[1]*cells[2]))**c
            angle=np.pi/(1+w)
            spread=np.pi*c*w*np.sin(angle)/(1+w)**2*np.sqrt(np.sum(1/cells)/180)
            return np.cos(angle),spread
        r0,s0=bp(.1)
        r1,s1=bp(.36)
        normal=norm(loc=r1,scale=s1)
        width=norm.isf(.025)*s0
        expected=normal.cdf(r0-width)+normal.sf(r0+width)
        result=run(args)
        np.testing.assert_allclose([result["null_statistic"],result["alternative_statistic"],result["standard_error"],result["achieved_power"]],
                                   [r0,r1,s0,expected],atol=1e-9)
        for design,law,tails,ratio,baseline,method,n in [
            ("logistic_power","normal","two",1.5,.5,"wald",355),
            ("logistic_power","normal","two",1.5,.5,"corrected",337),
            ("logistic_power","normal","two",1.5,.5,"hsieh",317),
            ("logistic_power","binary","two",(.1/.9)/(.05/.95),.05,"hsieh",1437),
            ("poisson_power","binary","one",1.3,.85,"corrected",649),
            ("poisson_power","binary","one",1.3,.85,"wald",655),
            ("poisson_power","binary","one",1.3,.85,"signorini",697)]:
            args=dict(test=design,predictor_law=law,tails=tails,effect_size=ratio,baseline=baseline,
                      procedure=method,alpha=.05,power=.95,other_r2=0,exposure=1,predictor_mean=0,
                      predictor_sd=1,binary_probability=.5,sample_size=n)
            r=run(dict(args,analysis_type="a_priori"))
            assert r["sample_size"]==n,(args,r)
            target=r["achieved_power"]
            directional=run(dict(args,analysis_type="sensitivity",power=target))
            np.testing.assert_allclose([directional["effect_size"],directional["achieved_power"]],[ratio,target],atol=1e-8)
            for mode in ("post_hoc","criterion","compromise"):
                fixed=run(dict(args,analysis_type=mode,power=target,beta_alpha_ratio=(1-target)/.05))
                np.testing.assert_allclose([fixed["alpha"],fixed["achieved_power"]],[.05,target],atol=1e-9)
        for law,beta,expected,extra in [
            ("uniform",-.4,.4745,dict(lower_x=0,upper_x=1)),
            ("exponential",-.4,.518,dict(rate_x=3)),
            ("lognormal",-.1,.695,dict(predictor_sd=1,predictor_mean=0)),
            ("poisson",-.4,.972,dict(rate_x=.5))]:
            r=run(dict(test="poisson_power",analysis_type="post_hoc",sample_size=200,
                       baseline=np.exp(.5),exposure=1,other_r2=0,effect_size=np.exp(beta),
                       predictor_law=law,tails="two",alpha=.05,procedure="wald",**extra))
            assert abs(r["achieved_power"]-expected)<.001,(law,r)
        base=dict(test="pearson_exact",null_correlation=.6,effect_size=.65,alpha=.05,power=.95,tails="two",sample_size=1928)
        for mode in ("a_priori","sensitivity","criterion","compromise","post_hoc"):
            r=run(dict(base,analysis_type=mode,power=.95 if mode=="a_priori" else .950028,beta_alpha_ratio=(1-.950028)/.05))
            assert r["sample_size"]==1928
            np.testing.assert_allclose([r["effect_size"],r["lower_critical"],r["upper_critical"],r["achieved_power"]],
                                       [.65,.570748,.627920,.950028],atol=2e-6,rtol=0)
        for design, baseline, ratio in [("logistic_power",.2,2.1),("poisson_power",.8,1.5)]:
            logistic=design=="logistic_power"
            first=baseline
            second=baseline*ratio/(1-baseline+baseline*ratio) if logistic else baseline*ratio
            mean=.55*first+.45*second
            entropy=lambda p:p*np.log(p)+((1-p)*np.log(1-p) if logistic else 0)
            variances=[p*(1-p) if logistic else p for p in (first,second)]
            for procedure,nc in [
                ("expected_lr",160*2*(.55*entropy(first)+.45*entropy(second)-entropy(mean))),
                ("expected_wald",160*np.log(ratio)**2/(1/(.55*variances[0])+1/(.45*variances[1]))),
            ]:
                args=dict(test=design,baseline=baseline,effect_size=ratio,procedure=procedure,exposure=1,
                          sample_size=160,other_r2=0,predictor_law="binary",binary_probability=.45,tails="two",alpha=.05)
                cutoff=chi2.isf(.05,1)
                expected=ncx2.sf(cutoff,1,nc)
                result=run(dict(args,analysis_type="post_hoc"))
                empirical=run(dict(args,analysis_type="post_hoc",predictor_law="empirical",
                                   predictor_values=[0,1],predictor_weights=[55,45]))
                np.testing.assert_allclose(empirical["achieved_power"],result["achieved_power"],atol=1e-10)
                np.testing.assert_allclose([result["critical_chi_square"],result["noncentrality"],result["achieved_power"]],
                                           [cutoff,nc,expected],atol=1e-9)
        zargs=dict(test="pearson_z",null_correlation=.2,effect_size=.4,sample_size=130,alpha=.05,tails="two")
        zcrit=norm.isf(.025)
        shift=(np.arctanh(.4)-np.arctanh(.2))*np.sqrt(127)
        target=norm.sf(zcrit-shift)+norm.cdf(-zcrit-shift)
        for mode in ("post_hoc","criterion","compromise","sensitivity"):
            r=run(dict(zargs,analysis_type=mode,power=target,beta_alpha_ratio=(1-target)/.05))
            np.testing.assert_allclose([r["effect_size"],r["alpha"],r["achieved_power"]],[.4,.05,target],atol=1e-8)
        # Conditional on the predictor norm, the correlation t statistic has
        # a noncentral t distribution. Integrate over that random norm.
        for n,null,alt,tails in [(5,-.72,-.35,"one"),(12,.48,-.2,"two"),(36,0,.45,"one")]:
            base=dict(test="pearson_exact",sample_size=n,null_correlation=null,effect_size=alt,
                      tails=tails,alpha=.05,analysis_type="post_hoc")
            result=run(base)
            def ref(rho):
                def term(u):
                    delta=rho*u/np.sqrt(1-rho*rho)
                    prob=0
                    for key,fn in [("lower_critical",nct.cdf),("upper_critical",nct.sf)]:
                        r=result[key]
                        if r is not None:
                            prob+=fn(r*np.sqrt((n-2)/(1-r*r)),n-2,delta)
                    return chi.pdf(u,n-1)*prob
                return quad(term,0,chi.isf(1e-13,n-1))[0]
            np.testing.assert_allclose([ref(null),ref(alt)],[.05,result["achieved_power"]],atol=1e-9)
        for test,x,others,n,expected in [
            ("dependent_shared",.4,dict(correlation_bc=.5),144,.801161),
            ("dependent_distinct",.1,dict(correlation_ac=.5,correlation_ad=.4,correlation_bc=-.4,correlation_bd=.8),886,.800093)]:
            base=dict(test=test,correlation_ab=x,effect_size=.2,sample_size=n,power=.8,alpha=.05,tails="one",**others)
            assert run(dict(base,analysis_type="a_priori"))["sample_size"]==n
            observed=run(dict(base,analysis_type="post_hoc"))["achieved_power"]
            assert abs(observed-expected)<.00007
            expected=observed
            for mode in ("post_hoc","criterion","sensitivity","compromise"):
                r=run(dict(base,analysis_type=mode,power=expected,beta_alpha_ratio=(1-expected)/.05,
                           direction="decrease" if x>.2 else "increase"))
                np.testing.assert_allclose([r["alpha"],r["achieved_power"],r["effect_size"]],
                                           [.05,expected,.2],atol=2e-6,rtol=0)
        # Fit the numerator's first three cumulants independently, then
        # evaluate the implied scaled noncentral F law with SciPy.
        for null,alt in [(0.0,.15),(.16,.3)]:
            n,p=85,4
            def lee_law(rho_squared):
                v=n-1
                A,B,C=[p+v*((1-rho_squared)**(-m)-1) for m in (1,2,3)]
                roots=np.roots([A,-2*B,C])
                g=min(np.real(roots))
                delta=B/g**2-A/g
                df=A/g-delta
                return ncf(df,n-p-1,max(0,delta)),g*df/(n-p-1)
            h0,s0=lee_law(null)
            h1,s1=lee_law(alt)
            odds=h0.isf(.05)*s0
            expected=h1.sf(odds/s1)
            args=dict(test="random_regression",r2_method="lee",sample_size=n,predictors=p,
                      null_r2=null,effect_size=alt,alpha=.05,tails="one")
            for mode in ("post_hoc","criterion","sensitivity","compromise"):
                r=run(dict(args,analysis_type=mode,power=expected,beta_alpha_ratio=(1-expected)/.05))
                np.testing.assert_allclose([r["alpha"],r["achieved_power"],r["effect_size"],r["upper_critical"]],
                                           [.05,expected,alt,odds/(1+odds)],atol=1e-8)
        for n,null,alt,critical,expected in [(95,0.,.1,.115170,.662627),(100,.3,.4,.456625,.346482)]:
            base=dict(test="random_regression",sample_size=n,predictors=5,null_r2=null,effect_size=alt,
                      tails="one",alpha=.05)
            for mode in ("post_hoc","sensitivity","criterion","compromise"):
                r=run(dict(base,analysis_type=mode,power=expected,beta_alpha_ratio=(1-expected)/.05))
                np.testing.assert_allclose([r["upper_critical"],r["achieved_power"],r["effect_size"]],
                                           [critical,expected,alt],atol=2e-6,rtol=0)
        assert run(dict(base,analysis_type="a_priori",null_r2=.2,effect_size=.05,power=.9))["sample_size"]==153
        slope_one=dict(test="slope_one",predictor_sd=7.5,outcome_sd=4,null_slope=0,
                       effect_size=-.0667,sample_size=100,direction="decrease")
        slope_two=dict(test="slope_two",predictor_sd=9.02914,predictor_sd_2=11.86779,residual_sd=.5578413,
                       effect_size=.01592,sample_size=419,group_1=163,group_2=256,allocation_ratio=1.571428)
        # Recover the intercept-difference SE independently from (X'X)^−1.
        sizes=(32,48)
        blocks=[]
        for group,(n,mu,sd) in enumerate(zip(sizes,(-1.2,.7),(.8,1.4))):
            x=mu+sd*np.tile([-1.,1.],n//2)
            blocks.append(np.column_stack([np.ones(n),np.full(n,group),x]))
        X=np.vstack(blocks)
        delta=.65/(1.2*np.sqrt(np.linalg.inv(X.T@X)[1,1]))
        intercept=dict(test="intercept_two",effect_size=.65,sample_size=80,allocation_ratio=1.5,
                       group_1=32,group_2=48,predictor_mean=-1.2,predictor_mean_2=.7,
                       predictor_sd=.8,predictor_sd_2=1.4,residual_sd=1.2)
        for args,delta,df in [(intercept,delta,77),(slope_one,-1.260522,98),(slope_two,.01592/(.5578413*np.sqrt(1/(163*9.02914**2)+1/(256*11.86779**2))),415)]:
            for tails in ("one","two"):
                critical=t.isf(.05 if tails=="one" else .025,df)
                expected=nct.sf(critical,df,abs(delta))
                if tails=="two":
                    expected+=nct.cdf(-critical,df,abs(delta))
                for mode in ("post_hoc","sensitivity","criterion","compromise"):
                    r=run(dict(args,tails=tails,alpha=.05,power=expected,
                               beta_alpha_ratio=(1-expected)/.05,analysis_type=mode))
                    np.testing.assert_allclose([r["achieved_power"],r["alpha"],r["noncentrality"]],
                                               [expected,.05,delta],atol=2e-6,rtol=0)
            planned=run(dict(args,analysis_type="a_priori",tails="two",alpha=.05,power=.8))
            assert planned["achieved_power"]>=.8
        assert [planned["group_1"],planned["group_2"]]==[163,255]
        base=dict(test="regression_coefficient",sample_size=64,predictors=4,alpha=.05,effect_size=.11)
        for tails in ("one","two"):
            crit=t.isf(.05 if tails=="one" else .025,59)
            delta=np.sqrt(64*.11)
            target=nct.sf(crit,59,delta)+(nct.cdf(-crit,59,delta) if tails=="two" else 0)
            for mode in ("post_hoc","sensitivity","criterion","compromise","a_priori"):
                r=run(dict(base,analysis_type=mode,tails=tails,power=target-1e-10,beta_alpha_ratio=(1-target)/.05))
                np.testing.assert_allclose([r["sample_size"],r["alpha"],r["effect_size"],r["achieved_power"]],[64,.05,.11,target],atol=1e-7)
        for test,extra,expected in [
            ("generic_f",dict(denominator_df=32),ncf.sf(f.isf(.05,3,32),3,32,2.7)),
            ("generic_chi",{},ncx2.sf(chi2.isf(.05,3),3,2.7)),
            ("generic_z",dict(alternative_sd=1.4),norm.sf(norm.isf(.025),2.7,1.4)+norm.cdf(-norm.isf(.025),2.7,1.4))]:
            base=dict(test=test,degrees_of_freedom=3,sample_size=55,alpha=.05,effect_size=2.7,tails="two",**extra)
            for mode in ("post_hoc","criterion","compromise","sensitivity"):
                r=run(dict(base,analysis_type=mode,power=expected,beta_alpha_ratio=(1-expected)/.05))
                np.testing.assert_allclose([r["alpha"],r["effect_size"],r["achieved_power"]],[.05,2.7,expected],atol=2e-7)
        for delta in (-1.25, 0., 2.5):
            for tails in ("one","two"):
                args=dict(test="generic_t",sample_size=25,degrees_of_freedom=24,
                          effect_size=delta,tails=tails,alpha=.05)
                critical=t.isf(.025 if tails=="two" else .05,24)
                expected=nct.sf(critical,24,abs(delta))
                if tails=="two":
                    expected+=nct.cdf(-critical,24,abs(delta))
                for mode in ("post_hoc","criterion","compromise","sensitivity"):
                    r=run(dict(args,analysis_type=mode,power=expected,beta_alpha_ratio=(1-expected)/.05))
                    np.testing.assert_allclose([r["achieved_power"],r["alpha"]],[expected,.05],atol=2e-7)
        for pooled in (True,False):
            for correct in (True,False):
                base=dict(test="proportions_z",sample_size=150,group_1=50,group_2=100,proportion_1=.35,
                          proportion_2=.18,alpha=.05,tails="two",direction="decrease",
                          continuity=correct,variance_method="pooled" if pooled else "unpooled")
                phat=(50*.35+100*.18)/150
                se=np.sqrt(.35*.65/50+.18*.82/100)
                null=np.sqrt(phat*(1-phat)*.03) if pooled else se
                cutoff=norm.isf(.025)*null+.015*correct
                target=norm.sf(cutoff,.17,se)+norm.cdf(-cutoff,.17,se)
                for mode in ("post_hoc","criterion","compromise","sensitivity"):
                    out=run(dict(base,analysis_type=mode,power=target,beta_alpha_ratio=(1-target)/.05))
                    np.testing.assert_allclose([out["achieved_power"],out["alpha"],out["proportion_2"]],
                                               [target,.05,.18],atol=1e-9)
                planned=run(dict(base,analysis_type="a_priori",power=.8,allocation_ratio=2))
                a,b=planned["group_1"],planned["group_2"]
                assert planned["achieved_power"]>=.8 and b==2*a
                prev=run(dict(base,analysis_type="post_hoc",sample_size=a+b-3,group_1=a-1,group_2=b-2))
                assert prev["achieved_power"]<.8
        def fisher_reference(a, b, p, q, tails):
            alternative = "two-sided" if tails == "two" else ("less" if p <= q else "greater")
            return sum(binom.pmf(x,a,p) * binom.pmf(y,b,q)
                       for x in range(a+1) for y in range(b+1)
                       if fisher_exact([[x,a-x],[y,b-y]],alternative=alternative).pvalue <= .05 + 1e-12)
        for a,b,p,q in [(5,9,.15,.65),(9,5,.65,.15),(6,6,.2,.8),(9,8,.4,.4),(4,5,0,1)]:
            for tails in ("one","two"):
                args=dict(test="fisher_exact",alpha=.05,proportion_1=p,proportion_2=q,tails=tails)
                result=run(dict(args,analysis_type="post_hoc",sample_size=a+b,group_1=a,group_2=b))
                np.testing.assert_allclose(result["achieved_power"],fisher_reference(a,b,p,q,tails),atol=1e-12,rtol=0)
        for ordering in ("pearson","likelihood"):
            a,b,p,q=11,7,.21,.69
            expected=0.
            for total in range(1,a+b):
                xs=np.arange(max(0,total-b),min(total,a)+1)
                obs=np.array([xs,a-xs,total-xs,b-total+xs]).T
                exp=np.array([a*total,a*(a+b-total),b*total,b*(a+b-total)])/(a+b)
                if ordering=="pearson":
                    score=((obs-exp)**2/exp).sum(axis=1)
                else:
                    score=(obs*np.log(np.maximum(obs,1)/exp)).sum(axis=1)
                mass=hypergeom.pmf(xs,a+b,total,a)
                for x,stat in zip(xs,score):
                    if mass[score>=stat-1e-11].sum()<=.05+1e-12:
                        expected+=binom.pmf(x,a,p)*binom.pmf(total-x,b,q)
            result=run(dict(test="fisher_exact",analysis_type="post_hoc",alpha=.05,tails="two",
                            proportion_1=p,proportion_2=q,group_1=a,group_2=b,sample_size=a+b,ordering=ordering))
            np.testing.assert_allclose(result["achieved_power"],expected,atol=1e-12)
        p,q=args["proportion_1"],args["proportion_2"]
        result=run(dict(args,analysis_type="a_priori",allocation_ratio=1,power=.8))
        for n in range(2,result["sample_size"]+1):
            a=(n+1)//2
            assert (fisher_reference(a,n-a,p,q,tails)>=.8)==(n==result["sample_size"])
        print("Study Planner manual examples and independent reference checks passed.")
    finally:
        process.kill()
